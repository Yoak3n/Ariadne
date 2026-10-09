//! rubric grader（P5）：**独立上下文 + 强制产证**。
//!
//! docs §6.9 第 3 条：默认失效模式是「全部通过」——所以每个分数必须带框架内的
//! 具体引用（节点名 / 边 / 来源 id）作为证据；六个轴缺一即评分无效。
//!
//! 独立上下文：评分员是**另起的 agent**（专属会话与提示词段，不共享生成线的上下文）。

use std::sync::Arc;

use cos::llm::LlmAdapter;
use cos::system_prompt::PromptSection;
use cos::{run_turn, UserMessage};

use crate::agent::{assemble_agent, AgentSetup, AgentTools};
use crate::db::StateDb;

/// 评分轴（与提示词段一致）。
pub(super) const AXES: [&str; 6] = ["覆盖", "深度", "冗余", "粒度", "前提", "可审计"];

/// 一个轴的得分与证据。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AxisScore {
    /// 轴名（[`AXES`] 之一）。
    pub name: String,
    /// 1–5。
    pub score: u8,
    /// 证据（框架内引用；空 = 无效）。
    pub evidence: Vec<String>,
}

/// 一次评分结果。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GradeReport {
    /// 六轴得分。
    pub axes: Vec<AxisScore>,
    /// 两三句总评。
    pub summary: String,
}

impl GradeReport {
    /// 总分（六轴之和；对照用）。
    pub fn total(&self) -> u32 {
        self.axes.iter().map(|axis| axis.score as u32).sum()
    }

    /// 各轴平均分。
    pub fn average(&self) -> f64 {
        if self.axes.is_empty() {
            0.0
        } else {
            self.total() as f64 / self.axes.len() as f64
        }
    }
}

/// 解析评分回复：取最后一个 ```json 围栏块（或裸 JSON），并**强校验**——
/// 六轴齐全、score 1–5、每轴证据非空（无证据的分数即无效，默认「全部通过」的防线）。
pub(super) fn parse_grade(reply: &str) -> Result<GradeReport, String> {
    let json_text = extract_json(reply).ok_or_else(|| "评分回复里没有 JSON 块".to_string())?;
    let value: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("评分 JSON 解析失败: {e}"))?;
    let axes_value = value
        .get("axes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "评分 JSON 缺 axes".to_string())?;
    let mut axes = Vec::new();
    for item in axes_value {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "评分项缺 name".to_string())?
            .to_string();
        let score = item
            .get("score")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("评分项「{name}」缺 score"))?;
        if !(1..=5).contains(&score) {
            return Err(format!(
                "评分项「{name}」的 score 越界（{score}，要求 1–5）"
            ));
        }
        let evidence: Vec<String> = item
            .get("evidence")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|e| e.as_str())
                    .map(str::trim)
                    .filter(|e| !e.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if evidence.is_empty() {
            return Err(format!(
                "评分项「{name}」没有证据引用——强制产证的防线（默认失效模式是全部通过）"
            ));
        }
        axes.push(AxisScore {
            name,
            score: score as u8,
            evidence,
        });
    }
    for axis in AXES {
        if !axes.iter().any(|a| a.name == axis) {
            return Err(format!("评分缺少轴「{axis}」（六轴必须齐全）"));
        }
    }
    let summary = value
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Ok(GradeReport { axes, summary })
}

/// 取回复里最后一个 ```json 围栏块（没有围栏时退回整段尝试）。
fn extract_json(reply: &str) -> Option<&str> {
    let mut cursor = reply;
    let mut found: Option<&str> = None;
    while let Some(start) = cursor.find("```json") {
        let rest = &cursor[start + "```json".len()..];
        if let Some(end) = rest.find("```") {
            found = Some(rest[..end].trim());
            cursor = &rest[end + 3..];
        } else {
            break;
        }
    }
    found.or_else(|| {
        let trimmed = reply.trim();
        (trimmed.starts_with('{') && trimmed.ends_with('}')).then_some(trimmed)
    })
}

/// 框架摘要（评分员的输入）：节点（阅读序 + 证据等级 + 分章规格要点）+ 来源台账。
///
/// 限额 ~6000 字符：超出的按阅读序截断（评分员看的是框架结构，不是全文）。
pub(super) fn outline_digest(
    db: &StateDb,
    domain_id: &str,
    limit: usize,
) -> Result<String, String> {
    let nodes = db.list_nodes(domain_id)?;
    let specs = db.list_chapter_specs(domain_id)?;
    let spec_of = |node_id: &str| specs.iter().find(|s| s.node_id == node_id);
    let sources = db.list_sources(domain_id)?;
    let mut text = String::new();
    for (index, node) in nodes.iter().enumerate() {
        let spec = spec_of(&node.id);
        let objectives = spec
            .map(|s| s.objectives.join("；"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "（无规格）".to_string());
        let acceptance = spec
            .map(|s| s.acceptance.join("；"))
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        text.push_str(&format!(
            "[{}] {}《{}》依据={} 目标：{}{}\n",
            index,
            "· ".repeat(node.depth.saturating_sub(1) as usize),
            node.label,
            node.evidence_grade,
            objectives,
            if acceptance.is_empty() {
                String::new()
            } else {
                format!(" 验收：{acceptance}")
            }
        ));
        if text.chars().count() >= limit {
            text.push_str("（框架摘要按阅读序截断）\n");
            break;
        }
    }
    text.push_str("\n来源台账：\n");
    for source in &sources {
        text.push_str(&format!(
            "{} [{}] {}{}\n",
            source.id,
            source.grade,
            source.title,
            if source.fetched_at.is_some() {
                "（已抓取）"
            } else {
                "（未抓取）"
            }
        ));
    }
    Ok(text)
}

/// 评分员的系统提示词段（core + eval-grade；段序走同一套刻度）。
fn sections() -> Vec<PromptSection> {
    vec![
        crate::prompts::section(crate::prompts::CORE, crate::prompts::ORDER_CORE),
        crate::prompts::section(crate::prompts::EVAL_GRADE, crate::prompts::ORDER_ROLE),
    ]
}

/// 起一个独立的评分 agent 并评一次。
pub(super) async fn grade(
    adapter: Arc<dyn LlmAdapter>,
    model: &str,
    digest: &str,
    session_id: &str,
) -> Result<GradeReport, String> {
    let setup = AgentSetup {
        domain: "评测".to_string(),
        session_id: session_id.to_string(),
        session_path: None,
        session: None,
        role: "eval-grader".to_string(),
        sections: sections(),
        tools: AgentTools::none(),
        snapshot: None,
        model: model.to_string(),
        max_tokens: 2048,
        adapter,
    };
    let (assembled, _) = assemble_agent(setup).await?;
    let task = format!(
        "以下是待评分的框架摘要：\n\n{digest}\n\n请按六个轴评分（每个分数必须带证据引用）。"
    );
    let summary = run_turn(&assembled.agent, UserMessage::new(task), None).await;
    if let Some(error) = &summary.error {
        return Err(format!("评分员调用失败: {error}"));
    }
    parse_grade(&summary.reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good_reply() -> String {
        let axes: Vec<serde_json::Value> = AXES
            .iter()
            .map(|name| {
                serde_json::json!({
                    "name": name, "score": 3, "evidence": ["节点《语言基础》"]
                })
            })
            .collect();
        let body = serde_json::json!({ "axes": axes, "summary": "中规中矩。" }).to_string();
        format!("评分如下：\n```json\n{body}\n```")
    }

    #[test]
    fn parses_six_axis_report_with_evidence() {
        let report = parse_grade(&good_reply()).expect("应能解析");
        assert_eq!(report.axes.len(), 6);
        assert_eq!(report.total(), 18);
        assert!((report.average() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_missing_axis_and_evidence() {
        let missing_axis = r#"{"axes":[{"name":"覆盖","score":3,"evidence":["x"]}],"summary":""}"#;
        let error = parse_grade(missing_axis).unwrap_err();
        assert!(error.contains("深度"), "{error}");

        let axes: Vec<serde_json::Value> = AXES
            .iter()
            .map(|name| {
                serde_json::json!({
                    "name": name, "score": 5,
                    "evidence": if *name == "深度" { serde_json::json!([]) } else { serde_json::json!(["x"]) }
                })
            })
            .collect();
        let no_evidence = serde_json::json!({ "axes": axes, "summary": "" }).to_string();
        let error = parse_grade(&no_evidence).unwrap_err();
        assert!(error.contains("证据"), "{error}");

        let axes: Vec<serde_json::Value> = AXES
            .iter()
            .map(|name| serde_json::json!({ "name": name, "score": 9, "evidence": ["x"] }))
            .collect();
        let bad_score = serde_json::json!({ "axes": axes, "summary": "" }).to_string();
        assert!(parse_grade(&bad_score).is_err(), "分数越界应拒");
    }

    /// 评分员是**独立 agent**（专属会话与提示词段）：用 mock 适配器跑一遍装配路径。
    #[tokio::test(flavor = "multi_thread")]
    async fn grader_runs_in_its_own_agent_context() {
        let adapter: Arc<dyn LlmAdapter> = Arc::new(cos_test_support::MockAdapter::new(
            "grade",
            vec![cos_test_support::MockReply::text(&good_reply())],
        ));
        let report = grade(adapter, "mock", "节点 1《语言基础》", "eval-grade-t1")
            .await
            .expect("评分应成功");
        assert_eq!(report.axes.len(), 6);
    }
}
