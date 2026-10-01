//! 主干陪伴 agent 的领域工具（总体设计 5.8 的授权切面）。
//!
//! 主干工具面 = `view_tree`（看图，下钻）+ `write_card`（落卡，受限，复用 [`crate::tools`]）
//! + `mark_pending`（记待补）。门槛仍在工具层——工具只做校验与收集，
//! 落库由一轮结束后统一 flush（与 `write_card` 同款：不在工具里摸数据库）。

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use crate::db::Snapshot;

#[cfg(test)]
mod tests;

/// 待补项类型（与 schema `path_entry.kind` 对齐）。
const PENDING_KINDS: [&str; 2] = ["pending", "digression"];

// ───────────────────────── 待补项收集 ─────────────────────────

/// 一条待落库的待补项。
#[derive(Debug, Clone)]
pub struct PendingItem {
    /// 类型：`pending`（待补）/ `digression`（岔路）。
    pub kind: String,
    /// 挂载节点的标签（落库时按标签解析行 id）。
    pub node: Option<String>,
    /// 说明。
    pub note: String,
}

/// 待补项仓储（工具写入，轮末 flush）。
#[derive(Default)]
pub struct PendingStore {
    items: Mutex<Vec<PendingItem>>,
}

impl PendingStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一条（调用方须先过校验）。
    pub fn add(&self, item: PendingItem) {
        self.items.lock().unwrap().push(item);
    }

    /// 快照（落库用）。
    pub fn list(&self) -> Vec<PendingItem> {
        self.items.lock().unwrap().clone()
    }
}

// ───────────────────────── view_tree ─────────────────────────

/// `view_tree` —— 看学习状态：不带参数给骨架，带 `node` 给该节点细节。
///
/// 状态摘要已在上下文里，这个工具用于**下钻**：某个节点的依据、来源、子节点、
/// 关联卡片与术语。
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

    let terms: Vec<&str> = snap
        .terms
        .iter()
        .filter(|t| t.node_id.as_deref() == Some(node.id.as_str()))
        .map(|t| t.term.as_str())
        .collect();
    if !terms.is_empty() {
        out.push_str(&format!("关联术语：{}\n", join(terms)));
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

// ───────────────────────── mark_pending ─────────────────────────

/// `mark_pending` —— 记一条待补项（「我想搞懂 X」或「X 的前置还没接触」）。
///
/// 工具层门槛：`kind` 词表、`note` 非空。落库在轮末统一 flush。
pub struct MarkPendingTool {
    store: Arc<PendingStore>,
}

impl MarkPendingTool {
    /// 新建（挂到共享仓储）。
    pub fn new(store: Arc<PendingStore>) -> Self {
        Self { store }
    }
}

impl Tool for MarkPendingTool {
    fn name(&self) -> &'static str {
        "mark_pending"
    }

    fn description(&self) -> &'static str {
        "记一条待补项，进 path_entry 表（用户可见、可勾掉）。两种用途：\
         ① 用户说「我想搞懂 X」；② 问题依赖用户尚未接触的前置。\
         注意：这是**记下来以后讲**，不是现在展开讲——避免递归术语爆炸。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "kind": { "type": "string", "enum": PENDING_KINDS, "description": "pending=待补；digression=岔路" },
                "node": { "type": "string", "description": "挂在哪个节点（节点名，可省略）" },
                "note": { "type": "string", "description": "待补说明" }
            },
            "required": ["kind", "note"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let store = self.store.clone();
        let arguments = run.arguments.clone();
        Box::pin(async move {
            let kind = arguments["kind"].as_str().unwrap_or("").to_string();
            let note = arguments["note"].as_str().unwrap_or("").trim().to_string();
            let node = arguments["node"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let reject = |code: &str, msg: String| {
                ToolOutcome::error(
                    msg,
                    ToolError {
                        name: "mark_pending".into(),
                        code: code.into(),
                    },
                )
            };

            if !PENDING_KINDS.contains(&kind.as_str()) {
                return Ok(reject(
                    "GATE_KIND",
                    format!("待补类型非法: {kind}（词表 {PENDING_KINDS:?}）"),
                ));
            }
            if note.is_empty() {
                return Ok(reject("BAD_ARGS", "note 不能为空".into()));
            }
            store.add(PendingItem {
                kind,
                node,
                note: note.clone(),
            });
            Ok(ToolOutcome::ok(format!("已记下待补项：{note}")))
        })
    }
}
