//! 分章规格（P3）的契约与工具层门槛（纯逻辑，可单测）。
//!
//! 图依赖的校验（角色对深度、序对阅读序、前置对依赖边、术语可解析、证据真抓过）
//! 需要库，属**编排层 flush 关口**（与研究阶段契约同一分层：工具只做形状与词表）。

/// 角色词表：由节点深度推出（1=章 / 2=节 / 3 及更深=条目）。
pub const ROLES: [&str; 3] = ["章", "节", "条目"];

/// 状态词表（ready = 可被写作阶段直接消费）。
pub const STATUSES: [&str; 2] = ["draft", "ready"];

/// 单次提交的规格条数上限（图可能比 40 大；分成多次提交，编排层按 node_id 合并）。
pub const MAX_SPECS_PER_CALL: usize = 40;

/// 一条分章规格（字段顺序 = 写入顺序，见 docs/research-agents.md §6.6）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChapterSpec {
    /// 对应节点行 id（任务消息给出的图内 id）。
    pub node_id: String,
    /// 角色（[`ROLES`] 之一；必须与节点深度一致，编排层重算校验）。
    pub role: String,
    /// 阅读序位置（0 起；与图谱阅读序同源）。
    pub order_index: i64,
    /// 可验证的学习目标。
    #[serde(default)]
    pub objectives: Vec<String>,
    /// 讲什么。
    #[serde(default)]
    pub scope_in: Vec<String>,
    /// 不讲什么。
    #[serde(default)]
    pub scope_out: Vec<String>,
    /// 前置节点行 id（**来自依赖边，不新编**）。
    #[serde(default)]
    pub prereqs: Vec<String>,
    /// 术语名（必须能在 term 表解析）。
    #[serde(default)]
    pub terms: Vec<String>,
    /// 证据来源行 id（**必须是已抓取过的 source**）。
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    /// 篇幅预算（自由文本，可省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_budget: Option<String>,
    /// 验收点（写作阶段的检查项）。
    #[serde(default)]
    pub acceptance: Vec<String>,
    /// 状态（[`STATUSES`] 之一）。
    #[serde(default = "default_status")]
    pub status: String,
}

fn default_status() -> String {
    "ready".to_string()
}

/// 一次 `submit_chapter_spec` 提交（可批量）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChapterSpecSubmission {
    /// 规格列表（数组序无所谓；落库按 order_index）。
    pub specs: Vec<ChapterSpec>,
}

/// 工具层门槛（形状 / 词表 / 非空实质字段）；图依赖校验在编排层。
pub fn validate_submission(submission: &ChapterSpecSubmission) -> Result<(), String> {
    if submission.specs.is_empty() {
        return Err("specs 不能为空（至少一条分章规格）".to_string());
    }
    if submission.specs.len() > MAX_SPECS_PER_CALL {
        return Err(format!(
            "单次最多提交 {MAX_SPECS_PER_CALL} 条规格（收到 {}）",
            submission.specs.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for spec in &submission.specs {
        if spec.node_id.trim().is_empty() {
            return Err("每条规格都要有 node_id".to_string());
        }
        if !seen.insert(spec.node_id.trim()) {
            return Err(format!("同一次提交里 node_id 重复：{}", spec.node_id));
        }
        if !ROLES.contains(&spec.role.as_str()) {
            return Err(format!(
                "角色必须是 {ROLES:?} 之一，收到: {}（由节点深度推出）",
                spec.role
            ));
        }
        if spec.order_index < 0 {
            return Err(format!("order_index 不能为负（收到 {}）", spec.order_index));
        }
        if spec.objectives.iter().all(|o| o.trim().is_empty()) {
            return Err(format!(
                "节点 {} 缺 objectives（可验证的学习目标，至少一条）",
                spec.node_id
            ));
        }
        if spec.acceptance.iter().all(|a| a.trim().is_empty()) {
            return Err(format!(
                "节点 {} 缺 acceptance（验收点，至少一条）",
                spec.node_id
            ));
        }
        if !STATUSES.contains(&spec.status.as_str()) {
            return Err(format!(
                "状态必须是 {STATUSES:?} 之一，收到: {}",
                spec.status
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_spec(node: &str) -> ChapterSpec {
        ChapterSpec {
            node_id: node.to_string(),
            role: "节".to_string(),
            order_index: 1,
            objectives: vec!["能说清 X".to_string()],
            scope_in: vec![],
            scope_out: vec![],
            prereqs: vec![],
            terms: vec![],
            evidence_ids: vec![],
            length_budget: None,
            acceptance: vec!["能复述 X".to_string()],
            status: "ready".to_string(),
        }
    }

    #[test]
    fn requires_objectives_and_acceptance() {
        let mut spec = ok_spec("nod_1");
        spec.objectives = vec!["  ".to_string()];
        let submission = ChapterSpecSubmission { specs: vec![spec] };
        let error = validate_submission(&submission).unwrap_err();
        assert!(error.contains("objectives"), "{error}");
    }

    #[test]
    fn validates_vocab_and_duplicates() {
        let mut spec = ok_spec("nod_1");
        spec.role = "篇".to_string();
        let submission = ChapterSpecSubmission { specs: vec![spec] };
        assert!(validate_submission(&submission).is_err(), "角色词表外应拒");

        let submission = ChapterSpecSubmission {
            specs: vec![ok_spec("nod_1"), ok_spec("nod_1")],
        };
        let error = validate_submission(&submission).unwrap_err();
        assert!(error.contains("重复"), "{error}");
    }

    #[test]
    fn optional_fields_are_lenient() {
        let submission = ChapterSpecSubmission {
            specs: vec![ok_spec("nod_1")],
        };
        assert!(
            validate_submission(&submission).is_ok(),
            "可选字段空缺省放行"
        );
    }
}
