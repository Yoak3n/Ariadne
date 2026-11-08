//! 课程修订（线① 的独立步骤）：按用户要求改大纲，不重新生成整张图。
//!
//! - [`digest`]：图 / 规格 / 来源 / 上一节正文；
//! - [`task`]：把用户要求放最前的任务消息；
//! - [`plan`]：跑一轮修订 agent，出改动清单 + 干跑报告（只读）；
//! - [`apply`]：整图校验 + 备份 + 事务落库；
//! - [`restart`]：归档旧会话、清位置与学习状态，保留图谱 / 规格 / 卡片 / 术语。

mod apply;
mod apply_support;
mod digest;
mod plan;
mod restart;
mod task;

#[cfg(test)]
mod tests;

pub use apply::{apply_revision, DryRunReport, RevisionApplied};
pub use plan::{plan_revision, ReviseParams, RevisionPlanResult};
pub use restart::{restart_course, RestartReport};
