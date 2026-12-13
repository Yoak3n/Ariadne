//! `NarratedTool`：给任意工具加一个可选的 `note` 参数——一句给人看的说明。
//!
//! 模型调用工具时写「这一步在做什么、为什么」，界面就显示这句话，而不是
//! `工具 fs_read_file {"path":"…"}`。内层工具自己没有 `note` 字段时，`note`
//! 在执行前剥掉；本身就有 `note` 业务字段的工具（如 `mark_pending` 的待补说明）
//! 保持原样，避免把业务参数吃掉。会话里的原始参数仍带着它，过程明细可以复用。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use serde_json::{json, Value};

/// 把内层工具包成带 `note` 说明的版本。
pub struct NarratedTool {
    inner: Arc<dyn Tool>,
    /// 内层工具自己没有 `note` 字段时才注入旁白；否则 `note` 是业务参数，不能动。
    inject_note: bool,
}

impl NarratedTool {
    /// 包一层；内层工具由调用方持有（通常是 `Arc` 克隆）。
    pub fn new(inner: Arc<dyn Tool>) -> Self {
        let inject_note = !has_note_property(&inner.parameters());
        Self { inner, inject_note }
    }
}

/// 工具的顶层 schema 是否已经有 `note`（例如 `mark_pending` 的待补说明）。
fn has_note_property(schema: &Value) -> bool {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .is_some_and(|properties| properties.contains_key("note"))
}

impl Tool for NarratedTool {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn description(&self) -> &'static str {
        self.inner.description()
    }

    fn parameters(&self) -> Value {
        let mut schema = self.inner.parameters();
        if !self.inject_note {
            return schema;
        }
        if let Some(object) = schema.as_object_mut() {
            let properties = object.entry("properties").or_insert_with(|| json!({}));
            if let Some(properties) = properties.as_object_mut() {
                properties.insert(
                    "note".to_string(),
                    json!({
                        "type": "string",
                        "description": "一句给人看的说明：这一步在做什么、为什么（不写参数细节）"
                    }),
                );
            }
        }
        schema
    }

    fn execute(
        &self,
        ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let mut cleaned = run.clone();
        if self.inject_note {
            if let Some(object) = cleaned.arguments.as_object_mut() {
                object.remove("note");
            }
        }
        self.inner.execute(ctx, &cleaned)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use cos::tools::{ToolCaller, ToolRun};

    use super::*;

    struct EchoTool {
        seen: Arc<Mutex<Option<Value>>>,
    }

    impl Tool for EchoTool {
        fn name(&self) -> &'static str {
            "echo"
        }

        fn description(&self) -> &'static str {
            "回声"
        }

        fn parameters(&self) -> Value {
            json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            })
        }

        fn execute(
            &self,
            _ctx: &Context,
            run: &ToolRun,
        ) -> Pin<
            Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>,
        > {
            *self.seen.lock().unwrap() = Some(run.arguments.clone());
            Box::pin(async move { Ok(ToolOutcome::ok("ok")) })
        }
    }

    /// 自带 `note` 业务字段的工具（真实例子是 `mark_pending`）。
    struct NoteTool {
        seen: Arc<Mutex<Option<Value>>>,
    }

    impl Tool for NoteTool {
        fn name(&self) -> &'static str {
            "note_tool"
        }

        fn description(&self) -> &'static str {
            "自带说明字段"
        }

        fn parameters(&self) -> Value {
            json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string" },
                    "note": { "type": "string", "description": "业务说明" }
                },
                "required": ["kind", "note"]
            })
        }

        fn execute(
            &self,
            _ctx: &Context,
            run: &ToolRun,
        ) -> Pin<
            Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>,
        > {
            *self.seen.lock().unwrap() = Some(run.arguments.clone());
            Box::pin(async move { Ok(ToolOutcome::ok("ok")) })
        }
    }

    fn run(arguments: Value) -> ToolRun {
        ToolRun {
            call_id: "c1".into(),
            name: "echo".into(),
            arguments,
            turn: 1,
            step: 1,
            caller: ToolCaller::default(),
        }
    }

    #[test]
    fn adds_an_optional_note_property_without_touching_required() {
        let seen = Arc::new(Mutex::new(None));
        let tool = NarratedTool::new(Arc::new(EchoTool { seen }));
        let schema = tool.parameters();
        assert_eq!(schema["properties"]["note"]["type"], "string");
        assert_eq!(schema["properties"]["path"]["type"], "string");
        assert_eq!(schema["required"], json!(["path"]));
    }

    #[tokio::test]
    async fn strips_note_before_reaching_the_inner_tool() {
        let seen = Arc::new(Mutex::new(None));
        let tool = NarratedTool::new(Arc::new(EchoTool { seen: seen.clone() }));
        let outcome = tool
            .execute(
                &Context::root(),
                &run(json!({"path": "src/main.rs", "note": "正在读入口文件"})),
            )
            .await
            .unwrap();
        assert!(!outcome.is_error);
        assert_eq!(
            seen.lock().unwrap().clone(),
            Some(json!({"path": "src/main.rs"}))
        );
    }

    /// 自带 `note` 的工具不注入旁白：schema 里的业务说明与必填不变。
    #[test]
    fn keeps_the_business_note_schema_for_tools_that_define_it() {
        let seen = Arc::new(Mutex::new(None));
        let tool = NarratedTool::new(Arc::new(NoteTool { seen }));
        let schema = tool.parameters();
        assert_eq!(schema["properties"]["note"]["description"], "业务说明");
        assert_eq!(schema["required"], json!(["kind", "note"]));
    }

    /// 自带 `note` 的工具原样收到业务 note，不会被执行前的旁白剥离吃掉。
    #[tokio::test]
    async fn keeps_the_business_note_for_tools_that_define_it() {
        let seen = Arc::new(Mutex::new(None));
        let tool = NarratedTool::new(Arc::new(NoteTool { seen: seen.clone() }));
        let outcome = tool
            .execute(
                &Context::root(),
                &run(json!({"kind": "pending", "note": "想搞懂闭包"})),
            )
            .await
            .unwrap();
        assert!(!outcome.is_error);
        assert_eq!(
            seen.lock().unwrap().clone(),
            Some(json!({"kind": "pending", "note": "想搞懂闭包"}))
        );
    }
}
