//! 修订输入摘要：当前图谱 + 分章规格 + 可引用来源 + 上一节正文。
//!
//! 为什么带上一节正文：用户是看了某一节才发现大纲问题的；只给图与规格，
//! 模型不知道「难在哪」。正文截断到 6000 字，够判断讲法，不会撑爆上下文。

use std::collections::HashMap;
use std::path::Path;

use crate::chat::session;
use crate::db::{ChapterSpecRow, StateDb};

/// 上一节正文最多带多少字符。
const LESSON_CHARS: usize = 6000;
/// 最近对话最多带多少字符（连续追问要能接上上文）。
const CHAT_CHARS: usize = 4000;

/// 组一份修订摘要。
pub fn revision_digest(
    db: &StateDb,
    domain_id: &str,
    chat_dir: &Path,
    domain_name: &str,
) -> Result<String, String> {
    let snap = db.snapshot(domain_id)?;
    if snap.nodes.is_empty() {
        return Ok("# 当前图谱\n（空图：还没有节点）\n".to_string());
    }
    let summaries = crate::db::node_summaries(db, domain_id).unwrap_or_default();
    let labels: HashMap<&str, &str> = snap
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.label.as_str()))
        .collect();
    let specs = db.list_chapter_specs(domain_id)?;
    let spec_by_node: HashMap<&str, &ChapterSpecRow> = specs
        .iter()
        .map(|spec| (spec.node_id.as_str(), spec))
        .collect();

    let mut text = String::from("# 当前图谱（阅读序；id 可用于引用）\n");
    for node in &snap.nodes {
        let indent = "  ".repeat(node.depth.saturating_sub(1) as usize);
        let parent = node
            .parent_id
            .as_deref()
            .and_then(|id| labels.get(id))
            .copied()
            .unwrap_or("（根）");
        let summary = summaries
            .get(&node.id)
            .map(String::as_str)
            .unwrap_or("（无概述）");
        text.push_str(&format!(
            "{indent}- 《{}》 id={} 深度={} 父=《{}》 依据={} 状态={} 概述={}\n",
            node.label, node.id, node.depth, parent, node.evidence_grade, node.lifecycle, summary
        ));
    }

    text.push_str("\n# 分章规格\n");
    for node in &snap.nodes {
        match spec_by_node.get(node.id.as_str()) {
            Some(spec) => {
                text.push_str(&format!(
                    "- 《{}》：角色 {}，阅读序 {}；目标 {}；讲什么 {}；不讲什么 {}；前置 {}；术语 {}；篇幅 {}；验收 {}\n",
                    node.label,
                    spec.role,
                    spec.order_index,
                    list(&spec.objectives),
                    list(&spec.scope_in),
                    list(&spec.scope_out),
                    list(&spec.prereqs),
                    list(&spec.terms),
                    spec.length_budget.as_deref().unwrap_or("（无）"),
                    list(&spec.acceptance),
                ));
            }
            None => text.push_str(&format!("- 《{}》：无规格\n", node.label)),
        }
    }

    text.push_str("\n# 现有边（prereq 是前置；related 是横向关联，不是前置）\n");
    if snap.edges.is_empty() {
        text.push_str("（空）\n");
    }
    for edge in &snap.edges {
        let pre = labels
            .get(edge.pre_id.as_str())
            .copied()
            .unwrap_or(edge.pre_id.as_str());
        let suc = labels
            .get(edge.suc_id.as_str())
            .copied()
            .unwrap_or(edge.suc_id.as_str());
        let arrow = if edge.kind == "prereq" { "→" } else { "↔" };
        let note = edge
            .note
            .as_deref()
            .filter(|note| !note.trim().is_empty())
            .map(|note| format!("；{note}"))
            .unwrap_or_default();
        text.push_str(&format!("- {pre} {arrow} {suc}{note}\n"));
    }

    text.push_str("\n# 可引用来源（id / 标题 / 等级 / 是否抓过）\n");
    for source in snap.sources.iter().take(80) {
        text.push_str(&format!(
            "- {} 《{}》 等级={} {}\n",
            source.id,
            source.title,
            source.grade,
            if source.fetched_at.is_some() {
                "已抓取"
            } else {
                "未抓取"
            }
        ));
    }
    if snap.sources.len() > 80 {
        text.push_str(&format!("- …（另有 {} 条，略）\n", snap.sources.len() - 80));
    }

    let current = snap
        .current_node_id
        .as_deref()
        .and_then(|id| labels.get(id))
        .copied();
    text.push_str(&format!(
        "\n# 当前位置\n{}\n",
        current
            .map(|label| format!("《{label}》"))
            .unwrap_or_else(|| "（未开始）".to_string())
    ));

    text.push_str("\n# 上一主线的正文（用户看到的那一节）\n");
    match session::last_trunk_text(chat_dir, domain_name) {
        Ok(Some(lesson)) => text.push_str(&truncate(&lesson, LESSON_CHARS)),
        Ok(None) => text.push_str("（还没有主线正文）\n"),
        Err(error) => text.push_str(&format!("（会话读不动：{error}）\n")),
    }
    text.push('\n');

    let chat = std::fs::read_to_string(chat_dir.join("grill.md")).unwrap_or_default();
    let chat_tail = tail(&chat, CHAT_CHARS);
    if !chat_tail.trim().is_empty() {
        text.push_str("\n# 最近对话（用于接上连续追问；本次要求在最上面）\n");
        text.push_str(&chat_tail);
        text.push('\n');
    }
    Ok(text)
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "（空）".to_string()
    } else {
        items.join("、")
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str("…（已截断）");
    out
}

/// 取文本尾部（按字符边界切，约 `max` 字）。
fn tail(text: &str, max: usize) -> String {
    let total = text.chars().count();
    if total <= max {
        return text.to_string();
    }
    let skip = total - max;
    text.char_indices()
        .nth(skip)
        .map(|(index, _)| text[index..].to_string())
        .unwrap_or_else(|| text.to_string())
}
