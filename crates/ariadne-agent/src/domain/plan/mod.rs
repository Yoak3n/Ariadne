//! 研究计划（P2 计划即状态）：契约 + 门槛 + 工具。
//!
//! 拆三块：`contract`（词表 / 类型 / `validate`，纯逻辑）、
//! `store`（本轮收集，工具写编排层读）、`tool`（`submit_plan` / `close_step` 本身）。
//!
//! 恢复语义在编排层：「取第一个未完成 step」续跑，已完成步不重做。

mod contract;
mod store;
mod tool;

pub use contract::{
    validate_close, validate_plan, PlanStep, PlanSubmission, StepClose, CLOSE_STATUSES,
    MAX_PLAN_STEPS, MIN_PLAN_STEPS, STEP_STATUSES, TARGET_GRADES,
};
pub use store::PlanStore;
pub use tool::{CloseStepTool, SubmitPlanTool};
