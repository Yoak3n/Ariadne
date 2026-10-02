//! `view_tree`：看学习状态（不带参数给骨架，带 `node` 给该节点细节）。
//!
//! 状态摘要已在上下文里，这个工具用于**下钻**：某个节点的依据、来源、子节点、
//! 关联卡片与术语（含未接触的前置）、未解决待补。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use crate::db::Snapshot;

/// `view_tree` 工具。
pub struct ViewTreeTool {
    snapshot: Arc<Snapshot>,
}

impl ViewTreeTool {
    /// 新建（挂本轮快照）。
    pub fn new(snapshot: Arc<Snapshot>) -> Self {
        Self { snapshot }
    }
}

impl Tool for ViewTreeTool {
    fn name(&self) -> &'static str {
        "view_tree"
    }

    fn description(&self) -> &'static str {
        "看学习状态：不带参数返回图谱骨架；带 node（节点名或 id）返回该节点的细节——\
         概述、依据等级、子节点、关联卡片与术语、未解决待补。用于下钻确认，不要用它重复读摘要。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "node": { "type": "string", "description": "节点名或节点 id（可省略）" }
            }
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let snap = self.snapshot.clone();
        let key = run.arguments["node"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        Box::pin(async move {
            let text = if key.is_empty() {
                outline(&snap)
            } else {
                node_detail(&snap, &key)
            };
            Ok(ToolOutcome::ok(text))
        })
    }
}

/// 骨架：根 + 一级分支及叶子数。
fn outline(snap: &Snapshot) -> String {
    if snap.nodes.is_empty() {
        return "图上还没有节点。".to_string();
    }
    let mut out = String::from("图谱骨架：\n");
    for root in snap.nodes.iter().filter(|n| n.depth == 1) {
        let branches: Vec<&str> = snap
            .nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(root.id.as_str()))
            .map(|n| n.label.as_str())
            .collect();
        out.push_str(&format!(
            "- {}（{} 个一级分支）：{}\n",
            root.label,
            branches.len(),
            branches.join("、")
        ));
    }
    out
}

/// 单节点细节。
fn node_detail(snap: &Snapshot, key: &str) -> String {
    let node = snap
        .nodes
        .iter()
        .find(|n| n.label == key)
        .or_else(|| snap.nodes.iter().find(|n| n.id == key));
    let Some(node) = node else {
        return format!("图上没有「{key}」。可调用 view_tree（不带参数）看骨架。");
    };

    let mut out = format!(
        "节点：{}（深度 {}，生命周期 {}，依据 {}）\n",
        node.label, node.depth, node.lifecycle, node.evidence_grade
    );

    let join = |items: Vec<&str>| items.join("、");
    let kids: Vec<&str> = snap
        .nodes
        .iter()
        .filter(|n| n.parent_id.as_deref() == Some(node.id.as_str()))
        .map(|n| n.label.as_str())
        .collect();
    if !kids.is_empty() {
        out.push_str(&format!("子节点：{}\n", join(kids)));
    }

    let sources: Vec<&str> = snap.sources.iter().map(|s| s.title.as_str()).collect();
    if !sources.is_empty() {
        out.push_str(&format!("可用来源：{}\n", join(sources)));
    }

    let cards: Vec<&str> = snap
        .cards
        .iter()
        .filter(|c| c.anchor_node_id.as_deref() == Some(node.id.as_str()))
        .map(|c| c.concept.as_str())
        .collect();
    if !cards.is_empty() {
        out.push_str(&format!("关联卡片：{}\n", join(cards)));
    }

    // 术语带上「未接触的前置」：那是解释该收敛在哪儿（设计 5.7）
    let terms: Vec<String> = snap
        .terms
        .iter()
        .filter(|t| t.node_id.as_deref() == Some(node.id.as_str()))
        .map(|t| {
            let unmet: Vec<&str> = t
                .prereqs
                .iter()
                .filter(|p| p.is_unmet())
                .map(|p| p.term.as_str())
                .collect();
            if unmet.is_empty() {
                t.term.clone()
            } else {
                format!("{}（前置未接触：{}）", t.term, unmet.join("、"))
            }
        })
        .collect();
    if !terms.is_empty() {
        out.push_str(&format!(
            "关联术语：{}\n",
            terms
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("、")
        ));
    }

    let pending: Vec<&str> = snap
        .path_entries
        .iter()
        .filter(|e| e.node_id.as_deref() == Some(node.id.as_str()) && e.resolved_at.is_none())
        .filter_map(|e| e.note.as_deref())
        .collect();
    if !pending.is_empty() {
        out.push_str(&format!("未解决待补：{}\n", join(pending)));
    }
    out
}
