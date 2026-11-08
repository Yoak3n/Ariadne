//! `submit_plan` / `close_step`：研究计划的提交与逐条收尾。
//!
//! 门槛在工具层（校验不过即拒收、留痕），落库由编排层 flush。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::{validate_close, validate_plan, PlanSubmission, StepClose, MAX_PLAN_STEPS};
use super::store::PlanStore;

/// `submit_plan` 工具：一次提交完整计划（子问题列表）。
pub struct SubmitPlanTool {
    store: Arc<PlanStore>,
}

impl SubmitPlanTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<PlanStore>) -> Self {
        Self { store }
    }
}

/// 构造模型可见的工具错误结果。
fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "plan".into(),
            code: code.into(),
        },
    )
}

impl Tool for SubmitPlanTool {
    fn name(&self) -> &'static str {
        "submit_plan"
    }

    fn description(&self) -> &'static str {
        "提交研究计划：把要弄清的事拆成覆盖型子问题列表（3–12 条，数组序 = 执行序）。\
         每条给 question（要回答什么）、可选 search_hint（检索式/来源方向）与 \
         target_grade（锚定/目录级/参考）。提交后计划进入逐条执行；\
         一次调用提交全部——执行阶段不再改计划。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "steps": {
                    "type": "array",
                    "maxItems": MAX_PLAN_STEPS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "question": { "type": "string", "description": "子问题（要回答什么）" },
                            "search_hint": { "type": "string", "description": "检索式 / 来源方向（可选）" },
                            "target_grade": { "type": "string", "enum": ["锚定", "目录级", "参考"],
                                              "description": "目标来源等级（可选）" }
                        },
                        "required": ["question"]
                    }
                }
            },
            "required": ["steps"]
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
            let plan: PlanSubmission = match serde_json::from_value(arguments) {
                Ok(plan) => plan,
                Err(error) => {
                    let message =
                        format!("研究计划参数解析失败（形状应为 {{\"steps\":[{{…}}]}}）: {error}");
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_PLAN", message));
                }
            };
            if let Err(message) = validate_plan(&plan) {
                store.record_rejection(message.clone());
                return Ok(tool_error("BAD_PLAN", message));
            }
            let count = plan.steps.len();
            store.submit(plan);
            Ok(ToolOutcome::ok(format!(
                "计划已提交：{count} 条子问题；执行阶段将按序逐条处理（每条都会用 close_step 收尾）。"
            )))
        })
    }
}

/// `close_step` 工具：把当前步骤收尾（`completed` / `blocked`）。
pub struct CloseStepTool {
    store: Arc<PlanStore>,
}

impl CloseStepTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<PlanStore>) -> Self {
        Self { store }
    }
}

impl Tool for CloseStepTool {
    fn name(&self) -> &'static str {
        "close_step"
    }

    fn description(&self) -> &'static str {
        "收尾当前研究步骤：status = completed（搞定了）/ blocked（做不动，写清原因），\
         result 写执行摘要——completed 写关键事实 + 来源 URL（真抓过的），blocked 写原因。\
         step_id 用任务消息里给出的那一个。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "step_id": { "type": "string", "description": "任务消息里给的 step_id" },
                "status": { "type": "string", "enum": ["completed", "blocked"],
                            "description": "终态：completed / blocked" },
                "result": { "type": "string", "description": "执行摘要（关键事实 + 来源 / 受阻原因）" }
            },
            "required": ["step_id", "status", "result"]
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
            let close: StepClose = match serde_json::from_value(arguments) {
                Ok(close) => close,
                Err(error) => {
                    let message = format!("close_step 参数解析失败: {error}");
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_CLOSE", message));
                }
            };
            if let Err(message) = validate_close(&close) {
                store.record_rejection(message.clone());
                return Ok(tool_error("BAD_CLOSE", message));
            }
            // 只允许收当前 step：模型抄错 id 时当场把正确 id 摆给它，别等编排层落库才发现。
            if let Some(current) = store.current_step() {
                if close.step_id != current {
                    let message = format!(
                        "step_id 必须是当前 step：{current}（你写的是 {}）。请照抄任务消息里的「当前 step」id。",
                        close.step_id
                    );
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_STEP", message));
                }
            }
            let (id, status) = (close.step_id.clone(), close.status.clone());
            store.close(close);
            Ok(ToolOutcome::ok(format!(
                "已记录收尾：{id} → {status}（编排层将落库）。"
            )))
        })
    }
}
