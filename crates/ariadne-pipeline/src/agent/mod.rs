//! 统一装配：三条线（生成 / 交流 / 检查）共用的 agent 装配入口。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）：
//! - [`assemble`] 装配过程本体（`assemble_agent` / `AgentSetup` / `AgentTools` / `Assembled`）；
//! - [`view`] 领域视图接缝的领域侧实现（`SnapshotView`）。
//!
//! 对外路径保持不变：调用方仍写 `crate::agent::assemble_agent`。

mod assemble;
pub mod view;

pub use assemble::profiles;
pub use assemble::{assemble_agent, toolbox, AgentSetup, AgentTools, Assembled};
