//! Ariadne 自有 turn/step 驱动器（cos-agent-loop 的移植，注册为 `ariadne-loop`）。
//!
//! 上游语义权威参考：`cos/crates/cos-agent-loop/src/lib.rs`。
//!
//! 状态机：`wake_driver` → `kick` → `turn`（turn/start 日志 →
//! pre-step waterfall → step：request/header 日志 → stream → assistant/chunk 逐条 →
//! assistant/message 日志 → turn/end 日志）。**每步先写日志再行动**（唯一事实源）。
//!
//! 与上游的差别：只有驱动 id（`loop` → `ariadne-loop`），语义保持一致，
//! 以便现有的 SessionEvent 词汇 / CLI / UI 无需改动。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）：
//! 内部状态在 [`core`]，turn/step 推进在 [`turn`]，`Agent` 契约实现在 [`agent`]，
//! 驱动 id 与工厂注册在 [`factory`]，子 agent 的 scope 父子接线在 [`scope`]，
//! 回合取消信号（在途工具协作收束）在 [`signal`]，失败轮的同轮续跑在 [`resume`]。

#![warn(missing_docs)]

mod agent;
mod compact;
mod context;
mod core;
mod factory;
mod interrupt;
mod nudge;
mod resume;
pub mod scope;
pub mod signal;
mod turn;

#[cfg(test)]
mod tests;

pub use context::{converge_floor, derive_messages_with_floor, CONVERGE_EVENT};
pub use factory::{anchor, build_ariadne_loop, LoopFactory, ARIADNE_LOOP_DRIVER_ID};
pub use nudge::WriteNudge;
pub use resume::ResumeTurn;
pub use signal::RunSignal;
