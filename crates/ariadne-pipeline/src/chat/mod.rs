//! 线②交流线：主干陪伴 agent + 支线（树状会话）。
//!
//! 会话形态与上下文机制见总体设计 5.9——**主干上下文不靠原始聊天记录**，
//! 靠四张表快照压成 digest 喂；每轮「读状态库 → 压摘要 → 跑一轮 → 沉淀回库」，
//! 连续性在库里，不在聊天记录里。
//!
//! 支线（岔路物理隔离）：对话不回流主干，只有折叠摘要回流主干视野。
//!
//! 领域工具（`view_tree` / `write_card` / `mark_pending` / `mark_term`）的实现
//! 已上移到 `ariadne_agent::domain`——工具面按线在 [`crate::assemble::AgentTools`] 选。

pub mod blocks;
pub mod branch;
pub mod converge;
pub mod learn;
pub mod materials;
pub mod reference;
pub mod section;
pub mod section_log;
pub mod session;
pub mod state_digest;
pub mod term_ask;
pub mod tree;
pub mod trunk;
