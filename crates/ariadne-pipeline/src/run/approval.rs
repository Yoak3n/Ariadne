//! 线② 命令审批的宿主接口：类型在能力层，交付面只负责把提示送到用户并回决议。
//!
//! 桌面端：`chat://approval` 事件 + `learning_approve` 命令；
//! CLI：打印命令，按 `--allow-risky` 自动决议（拒绝类永远拒绝）。

pub use ariadne_agent::tools::shell::{
    ApprovalBroker, ApprovalContext, ApprovalPrompt, ApprovalSink, ShellPolicy,
};
