//! `submit_chapter_spec`：为图谱节点提交分章规格（可批量）。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::{validate_submission, ChapterSpecSubmission, MAX_SPECS_PER_CALL, ROLES};
use super::store::ChapterSpecStore;

/// `submit_chapter_spec` 工具：一次可提交多条规格（按节点；单次 ≤ 40 条）。
pub struct SubmitChapterSpecTool {
    store: Arc<ChapterSpecStore>,
}

impl SubmitChapterSpecTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<ChapterSpecStore>) -> Self {
        Self { store }
    }
}

impl Tool for SubmitChapterSpecTool {
    fn name(&self) -> &'static str {
        "submit_chapter_spec"
    }

    fn description(&self) -> &'static str {
        "提交分章规格（写作阶段的输入）：为图谱节点逐个写规格，可批量（单次 ≤ 40 条）。\
         字段：node_id（任务消息给出的图内 id）、role（章/节/条目，由节点深度推出）、\
         order_index（阅读序位置，0 起）、objectives（可验证目标）、scope_in / scope_out\
         （讲什么/不讲什么）、prereqs（前置节点 id，来自依赖边不新编）、terms（术语名，\
         必须能在术语表解析）、evidence_ids（来源 id，必须是已抓取过的）、\
         length_budget（可省）、acceptance（验收点）、status（draft/ready）。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "specs": {
                    "type": "array",
                    "maxItems": MAX_SPECS_PER_CALL,
                    "items": {
                        "type": "object",
                        "properties": {
                            "node_id": { "type": "string" },
                            "role": { "type": "string", "enum": ROLES },
                            "order_index": { "type": "integer", "minimum": 0 },
                            "objectives": { "type": "array", "items": { "type": "string" } },
                            "scope_in": { "type": "array", "items": { "type": "string" } },
                            "scope_out": { "type": "array", "items": { "type": "string" } },
                            "prereqs": { "type": "array", "items": { "type": "string" } },
                            "terms": { "type": "array", "items": { "type": "string" } },
                            "evidence_ids": { "type": "array", "items": { "type": "string" } },
                            "length_budget": { "type": "string" },
                            "acceptance": { "type": "array", "items": { "type": "string" } },
                            "status": { "type": "string", "enum": ["draft", "ready"] }
                        },
                        "required": ["node_id", "role", "order_index", "objectives", "acceptance"]
                    }
                }
            },
            "required": ["specs"]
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
            let submission: ChapterSpecSubmission = match serde_json::from_value(arguments) {
                Ok(submission) => submission,
                Err(error) => {
                    let message =
                        format!("分章规格参数解析失败（形状应为 {{\"specs\":[{{…}}]}}）: {error}");
                    store.record_rejection(message.clone());
                    return Ok(ToolOutcome::error(
                        message,
                        ToolError {
                            name: "submit_chapter_spec".into(),
                            code: "BAD_SPEC".into(),
                        },
                    ));
                }
            };
            if let Err(message) = validate_submission(&submission) {
                store.record_rejection(message.clone());
                return Ok(ToolOutcome::error(
                    message,
                    ToolError {
                        name: "submit_chapter_spec".into(),
                        code: "BAD_SPEC".into(),
                    },
                ));
            }
            let count = submission.specs.len();
            store.accept(submission.specs);
            Ok(ToolOutcome::ok(format!(
                "已收下 {count} 条分章规格（编排层将按图谱重算校验后落库）。"
            )))
        })
    }
}
