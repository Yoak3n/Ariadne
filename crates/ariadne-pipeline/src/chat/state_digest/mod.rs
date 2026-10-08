//! 状态摘要：把四张表快照压成主干 agent 的上下文（总体设计 5.9）。
//!
//! 「主干上下文不靠原始聊天记录：靠四张表快照 + 记忆层 digest 喂——主干长寿靠
//! 记住状态，不是记住每句话。」这里就是那个 digest：纯函数、预算内截断、可单测。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）：
//! 入口与预算写入器在 [`digest`]，段落内容与优先级在 [`sections`]。

mod digest;
mod sections;

#[cfg(test)]
mod tests;

pub use digest::{state_digest, FoldedBranch, DEFAULT_BUDGET};
