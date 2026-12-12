//! `submit_framework_draft`：提交一棵知识框架草稿（只出方案，不写库）。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::{
    validate_draft, FrameworkDraft, MAX_DRAFT_DEPTH, MAX_DRAFT_NODES, MAX_LABEL_CHARS,
};
use super::store::FrameworkDraftStore;

fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "framework_draft".into(),
            code: code.into(),
        },
    )
}

/// `submit_framework_draft`：把框架画出来给用户看；用户可以直接改。
pub struct SubmitFrameworkDraftTool {
    store: Arc<FrameworkDraftStore>,
}

impl SubmitFrameworkDraftTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<FrameworkDraftStore>) -> Self {
        Self { store }
    }
}

impl Tool for SubmitFrameworkDraftTool {
    fn name(&self) -> &'static str {
        "submit_framework_draft"
    }

    fn description(&self) -> &'static str {
        "提交知识框架草稿（一棵树；只出方案，不写库）。root 是课程根，children 是章/节/条目；\
         label 全树唯一、深度最多 5 层、节点最多 500；title 是 2–24 字课程名。\
         用户给了部分框架时按原样保留、只补缺口；没有框架时按澄清结果画一版给用户改。\
         不要写规格、来源、术语——那些由后续阶段生成。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "课程名（2–24 字）" },
                "root": { "$ref": "#/$defs/node" },
                "notes": { "type": "string", "description": "取舍说明（可省）" }
            },
            "required": ["title", "root"],
            "$defs": {
                "node": {
                    "type": "object",
                    "properties": {
                        "label": {
                            "type": "string",
                            "description": format!("节点名（全树唯一，≤{MAX_LABEL_CHARS} 字）")
                        },
                        "children": {
                            "type": "array",
                            "items": { "$ref": "#/$defs/node" }
                        }
                    },
                    "required": ["label"]
                }
            },
            "description": format!(
                "根 = 第 1 层；最多 {MAX_DRAFT_DEPTH} 层、{MAX_DRAFT_NODES} 个节点"
            )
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
            let draft: FrameworkDraft = match serde_json::from_value(arguments) {
                Ok(draft) => draft,
                Err(error) => {
                    let message = format!(
                        "框架草稿参数解析失败（形状应为 {{title, root: {{label, children}}}}）: {error}"
                    );
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_DRAFT", message));
                }
            };
            let draft = match validate_draft(draft) {
                Ok(draft) => draft,
                Err(message) => {
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_DRAFT", message));
                }
            };
            let (nodes, depth, branches) =
                (draft.node_count(), draft.depth(), draft.branch_count());
            store.submit(draft);
            Ok(ToolOutcome::ok(format!(
                "框架草稿已提交：{nodes} 个节点 / {branches} 个一级分支 / {depth} 层"
            )))
        })
    }
}
