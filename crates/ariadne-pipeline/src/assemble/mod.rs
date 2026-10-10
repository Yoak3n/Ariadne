//! 统一装配：三条线（生成 / 交流 / 检查）共用的 agent 装配入口。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）：
//! - [`setup`] 装配过程本体（`assemble_agent` / `AgentSetup` / `AgentTools` / `Assembled`）；
//! - [`view`] 领域视图接缝的领域侧实现（`SnapshotView`）。
//!
//! 对外路径保持不变：调用方仍写 `crate::assemble::assemble_agent`。

mod setup;
pub mod view;

pub use setup::{assemble_agent, AgentSetup, AgentTools, Assembled};
