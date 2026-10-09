//! `mark_pending`：记一条待补项（「我想搞懂 X」或「X 的前置还没接触」）。
//!
//! 工具层门槛：`kind` 词表、`note` 非空。落库在轮末统一 flush。
//!
//! 读法是**只读快照**（`list()` 可重复读、不取走）：同轮既要落库又要报数。两族约定见
//! [`crate::domain`] 的模块说明。

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

/// 待补项类型（与 schema `path_entry.kind` 对齐）。
pub const PENDING_KINDS: [&str; 2] = ["pending", "digression"];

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

/// `mark_pending` 工具。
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
