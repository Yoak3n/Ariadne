//! 主干陪伴 agent 的领域工具（总体设计 5.8 的授权切面）。
//!
//! 主干工具面 = `view_tree`（看图，下钻）+ `write_card`（落卡，受限，复用 [`crate::tools`]）
//! + `mark_pending`（记待补）+ `mark_term`（术语表随聊更新，设计 5.7）。
//! 门槛仍在工具层——工具只做校验与收集，落库由一轮结束后统一 flush
//! （与 `write_card` 同款：不在工具里摸数据库）。
//!
//! 一个工具一个文件：[`view_tree`] 看状态、[`pending`] 记待补、[`term`] 维护术语表。

pub mod pending;
pub mod term;
pub mod view_tree;

#[cfg(test)]
mod tests;

pub use pending::{MarkPendingTool, PendingItem, PendingStore, PENDING_KINDS};
pub use term::{MarkTermTool, TermNote, TermStore};
pub use view_tree::ViewTreeTool;
