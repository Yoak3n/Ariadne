//! 命令工具：`run_command` + 风险策略 + 审批表。
//!
//! 教学线在**课程目录**里跑命令（读源码、`make`、跑测试）；模型给的命令先过
//! [`policy::classify`]：只读/构建类直接跑，改动类走 [`approval::ApprovalBroker`]，
//! 明确灾难性的直接拒。围栏只约束起始 `cwd`；命令本身以用户权限运行，审批弹窗
//! 是真正的闸门（文档里要说实话）。

use std::sync::Arc;

mod approval;
mod policy;
mod run;
mod tool;

pub use approval::{ApprovalBroker, ApprovalPrompt, ApprovalSink};
pub use policy::{classify, CommandRisk, ShellPolicy};
pub use tool::RunCommandTool;

/// 一条线的审批接线：工具侧等、宿主侧回。
#[derive(Clone)]
pub struct ApprovalContext {
    /// 待确认表（宿主持有同一个 `Arc` 才能回决议）。
    pub broker: Arc<ApprovalBroker>,
    /// 提示出口（桌面端发事件；CLI 打印并自动决议）。
    pub sink: Option<ApprovalSink>,
    /// 命令策略（白名单 / 超时 / 输出上限）。
    pub policy: ShellPolicy,
}
