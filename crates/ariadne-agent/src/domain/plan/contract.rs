//! 研究计划的契约与工具层门槛（纯逻辑，可单测）。
//!
//! 门槛分层与图谱校验器同一条：**只拒「写了但写错」，不拒「没写」**——
//! 可选字段（检索提示 / 目标等级）缺省一律放行。

use std::collections::HashSet;

/// 计划条数区间（覆盖型子问题列表：太少没信息量，太多跑不完）。
pub const MIN_PLAN_STEPS: usize = 3;
/// 计划条数上限。
pub const MAX_PLAN_STEPS: usize = 12;

/// 步骤四态（与 schema `research_step.status` 的 CHECK 对齐）。
pub const STEP_STATUSES: [&str; 4] = ["pending", "running", "completed", "blocked"];

/// `close_step` 允许写入的两态（终态；`pending`/`running` 由编排层自己推进）。
pub const CLOSE_STATUSES: [&str; 2] = ["completed", "blocked"];

/// 目标来源等级词表（与 `graph/types.rs` 的 `SOURCE_GRADES` 对齐；跨层镜像）。
pub const TARGET_GRADES: [&str; 3] = ["锚定", "目录级", "参考"];

/// 计划里的一条子问题。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlanStep {
    /// 要回答什么（一句话）。
    pub question: String,
    /// 检索式 / 来源方向提示（可省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_hint: Option<String>,
    /// 目标来源等级（[`TARGET_GRADES`] 之一；可省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_grade: Option<String>,
}

/// 一次 `submit_plan` 提交的完整计划。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlanSubmission {
    /// 子问题列表（数组序 = 执行序）。
    pub steps: Vec<PlanStep>,
}

/// 一次 `close_step`：把某一步收尾。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StepClose {
    /// 步骤行 id（任务消息里给的 `step_id`）。
    pub step_id: String,
    /// 终态（[`CLOSE_STATUSES`] 之一）。
    pub status: String,
    /// 执行结果摘要（completed：关键事实 + 来源；blocked：为什么做不动）。
    pub result: String,
}

/// 计划门槛：条数区间、问题非空且不重复、目标等级词表。
pub fn validate_plan(plan: &PlanSubmission) -> Result<(), String> {
    let count = plan.steps.len();
    if !(MIN_PLAN_STEPS..=MAX_PLAN_STEPS).contains(&count) {
        return Err(format!(
            "计划条数 {count} 越界（要求 {MIN_PLAN_STEPS}–{MAX_PLAN_STEPS} 条子问题）"
        ));
    }
    let mut seen = HashSet::new();
    for (index, step) in plan.steps.iter().enumerate() {
        let question = step.question.trim();
        if question.is_empty() {
            return Err(format!("第 {} 条缺 question（要回答什么）", index + 1));
        }
        if !seen.insert(question.to_string()) {
            return Err(format!("子问题重复：{question}"));
        }
        if let Some(grade) = &step.target_grade {
            if !TARGET_GRADES.contains(&grade.as_str()) {
                return Err(format!(
                    "目标来源等级非法: {grade}（词表 {TARGET_GRADES:?}）"
                ));
            }
        }
    }
    Ok(())
}

/// 收尾门槛：step id 非空、终态词表、结果非空（收尾而不留痕 = 写了但写错）。
pub fn validate_close(close: &StepClose) -> Result<(), String> {
    if close.step_id.trim().is_empty() {
        return Err("close_step 缺 step_id（用任务消息里给的 step_id）".to_string());
    }
    if !CLOSE_STATUSES.contains(&close.status.as_str()) {
        return Err(format!(
            "close_step 的 status 必须是 {CLOSE_STATUSES:?} 之一，收到: {}",
            close.status
        ));
    }
    if close.result.trim().is_empty() {
        return Err(
            "close_step 的 result 不能为空：completed 写关键事实 + 来源 URL，blocked 写原因"
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_of(questions: &[&str]) -> PlanSubmission {
        PlanSubmission {
            steps: questions
                .iter()
                .map(|q| PlanStep {
                    question: q.to_string(),
                    search_hint: None,
                    target_grade: None,
                })
                .collect(),
        }
    }

    #[test]
    fn plan_arity_and_uniqueness_are_enforced() {
        assert!(
            validate_plan(&plan_of(&["a", "b"])).is_err(),
            "少于 3 条应拒"
        );
        assert!(validate_plan(&plan_of(&["a", "b", "c"])).is_ok());
        assert!(
            validate_plan(&plan_of(&["a", "b", "a"])).is_err(),
            "重复子问题应拒"
        );
        let many: Vec<String> = (0..13).map(|i| format!("q{i}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(validate_plan(&plan_of(&many)).is_err(), "超过 12 条应拒");
    }

    #[test]
    fn optional_fields_are_lenient_but_vocab_is_strict() {
        let mut plan = plan_of(&["a", "b", "c"]);
        plan.steps[0].target_grade = Some("传说级".to_string());
        assert!(validate_plan(&plan).is_err(), "词表外的等级应拒");

        plan.steps[0].target_grade = Some("锚定".to_string());
        plan.steps[1].search_hint = Some("site:docs.python.org".to_string());
        assert!(validate_plan(&plan).is_ok(), "可选字段缺省/合法一律放行");
    }

    #[test]
    fn close_requires_terminal_state_and_result() {
        let ok = StepClose {
            step_id: "stp_1".into(),
            status: "completed".into(),
            result: "拿到了官方文档第 3 章".into(),
        };
        assert!(validate_close(&ok).is_ok());

        let pending = StepClose {
            status: "pending".into(),
            ..ok.clone()
        };
        assert!(validate_close(&pending).is_err(), "非终态应拒");

        let no_result = StepClose {
            result: "  ".into(),
            ..ok.clone()
        };
        assert!(validate_close(&no_result).is_err(), "空结果应拒");

        let no_id = StepClose {
            step_id: String::new(),
            ..ok
        };
        assert!(validate_close(&no_id).is_err(), "缺 step_id 应拒");
    }
}
