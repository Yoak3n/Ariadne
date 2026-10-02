//! 线②交流线：主干陪伴 agent + 支线（树状会话）。
//!
//! 会话形态与上下文机制见总体设计 5.9——**主干上下文不靠原始聊天记录**，
//! 靠四张表快照压成 digest 喂；每轮「读状态库 → 压摘要 → 跑一轮 → 沉淀回库」，
//! 连续性在库里，不在聊天记录里。
//!
//! 支线（岔路物理隔离）：对话不回流主干，只有折叠摘要回流主干视野。

pub mod branch;
pub mod session;
pub mod state_digest;
pub mod tools;
pub mod trunk;
