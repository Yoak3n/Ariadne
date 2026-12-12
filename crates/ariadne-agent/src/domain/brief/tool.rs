//! `submit_learning_brief`：把澄清结果收敛成一份结构化 brief。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::{validate_brief, LearningBrief, MAX_GOAL_CHARS, MAX_ITEM_CHARS};
use super::store::BriefStore;

fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "learning_brief".into(),
            code: code.into(),
        },
    )
}

/// `submit_learning_brief`：用户信息够了就提交；之后不再改目标。
pub struct SubmitLearningBriefTool {
    store: Arc<BriefStore>,
}

impl SubmitLearningBriefTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<BriefStore>) -> Self {
        Self { store }
    }
}

impl Tool for SubmitLearningBriefTool {
    fn name(&self) -> &'static str {
        "submit_learning_brief"
    }

    fn description(&self) -> &'static str {
        "提交澄清后的学习需求 brief（一份，后来覆盖先前）。只在信息足够时提交：\
         goal 是一句话目标（必填）；scope_in / scope_out 是要覆盖 / 明确不学；\
         starting_point 是起点；depth 是深浅；usage 是用途偏向；must_have 是必须包含；\
         materials_note 是材料说明；acceptance 是怎么算学会。没有把握的字段留空，\
         不要编。提交后不要再改目标，除非用户明确推翻。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "goal": { "type": "string", "description": "一句话目标（必填）" },
                "scope_in": { "type": "array", "items": { "type": "string" } },
                "scope_out": { "type": "array", "items": { "type": "string" } },
                "starting_point": { "type": "string" },
                "depth": { "type": "string" },
                "usage": { "type": "string" },
                "must_have": { "type": "array", "items": { "type": "string" } },
                "materials_note": { "type": "string" },
                "acceptance": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["goal"]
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
            let brief: LearningBrief = match serde_json::from_value(arguments) {
                Ok(brief) => brief,
                Err(error) => {
                    let message = format!(
                        "brief 参数解析失败（goal 必填，其余可省；单条最多 {MAX_GOAL_CHARS} 字）: {error}"
                    );
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_BRIEF", message));
                }
            };
            let brief = match validate_brief(brief) {
                Ok(brief) => brief,
                Err(message) => {
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_BRIEF", message));
                }
            };
            let goal = brief.goal.clone();
            store.submit(brief);
            Ok(ToolOutcome::ok(format!(
                "学习需求 brief 已提交：{goal}（单条说明最多 {MAX_ITEM_CHARS} 字）"
            )))
        })
    }
}
