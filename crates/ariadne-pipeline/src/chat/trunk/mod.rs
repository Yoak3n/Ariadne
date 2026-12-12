//! 线② 主干：一轮对话 = 读状态 → 压摘要 → 跑一轮 → 沉淀回库。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）：
//! 类型与一轮实现都在 [`turn`]；跨轮会话落盘在 [`crate::chat::session`]。
//!
//! 上下文机制按总体设计 5.9：**不靠原始聊天记录**，靠四张表快照压成 digest
//! （外加已折叠支线的摘要）。所以每轮都是自足的——连续性在库里，不在会话文件里。

mod cancel;
mod sections;
mod sediment;
mod summary;
mod turn;
mod types;

#[cfg(test)]
mod tests;

pub use turn::chat_turn;
pub use types::{ChatRequest, ChatTurn};
