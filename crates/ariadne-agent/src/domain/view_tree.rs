//! `view_tree`：看学习状态（不带参数给骨架，带 `node` 给该节点细节）。
//!
//! 状态摘要已在上下文里，这个工具用于**下钻**：某个节点的依据、来源、子节点、
//! 关联卡片与术语（含未接触的前置）、未解决待补。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::view::DomainView;

/// `view_tree` 工具。
pub struct ViewTreeTool {
    view: Arc<dyn DomainView>,
}

impl ViewTreeTool {
    /// 新建（挂本轮状态视图）。
    pub fn new(view: Arc<dyn DomainView>) -> Self {
        Self { view }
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
        let view = self.view.clone();
        let key = run.arguments["node"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        Box::pin(async move {
            let text = if key.is_empty() {
                outline(view.as_ref())
            } else {
                node_detail(view.as_ref(), &key)
            };
            Ok(ToolOutcome::ok(text))
        })
    }
}

/// 骨架：根 + 一级分支。
fn outline(view: &dyn DomainView) -> String {
    if view.is_empty() {
        return "图上还没有节点。".to_string();
    }
    let mut out = String::from("图谱骨架：\n");
    for root in view.roots() {
        let branches = view.children(&root.id);
        out.push_str(&format!(
            "- {}（{} 个一级分支）：{}\n",
            root.label,
            branches.len(),
            branches
                .iter()
                .map(|n| n.label.as_str())
                .collect::<Vec<_>>()
                .join("；")
        ));
    }
    out
}

/// 单节点细节。
fn node_detail(view: &dyn DomainView, key: &str) -> String {
    let Some(node) = view.find(key) else {
        return format!("图上没有「{key}」。可调用 view_tree（不带参数）看骨架。");
    };

    let mut out = format!(
        "节点：{}（深度 {}，生命周期 {}，依据 {}）\n",
        node.label, node.depth, node.lifecycle, node.evidence_grade
    );

    // 标签本身可能含「、」（如「数组、slice 与 string」），所以列表分隔用「；」，
    // 否则模型会把一个子节点读成两个（实测把三个子节点数成五个）。
    let join = |items: Vec<&str>| items.join("；");
    let kids_view = view.children(&node.id);
    let kids: Vec<&str> = kids_view.iter().map(|n| n.label.as_str()).collect();
    if !kids.is_empty() {
        out.push_str(&format!("子节点：{}\n", join(kids)));
    }

    let sources_view = view.sources();
    let sources: Vec<&str> = sources_view.iter().map(|s| s.title.as_str()).collect();
    if !sources.is_empty() {
        out.push_str(&format!("可用来源：{}\n", join(sources)));
    }

    let cards = view.cards_of(&node.id);
    if !cards.is_empty() {
        out.push_str(&format!("关联卡片：{}\n", cards.join("、")));
    }

    // 术语带上「未接触的前置」：那是解释该收敛在哪儿（设计 5.7）
    let terms: Vec<String> = view
        .terms_of(&node.id)
        .into_iter()
        .map(|(term, unmet)| {
            if unmet.is_empty() {
                term
            } else {
                format!("{term}（前置未接触：{}）", unmet.join("、"))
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

    let pending = view.pending_of(&node.id);
    if !pending.is_empty() {
        out.push_str(&format!("未解决待补：{}\n", pending.join("、")));
    }
    out
}
