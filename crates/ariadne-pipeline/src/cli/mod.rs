//! `ariadne` CLI 调试台：跑管线（`generate`）、灌外部图谱（`import`）、
//! 聊（`chat` / `branch`）与查状态（`inspect`）。
//!
//! 本模块**只做声明与 re-export**（AGENTS.md「`mod.rs` 不写业务」）：
//! - [`args`] 参数声明（clap）；
//! - [`dispatch`] 命令名 → 实现函数的分派；
//! - 其余同目录文件按职责一个流程一个文件：
//!   [`generate`] 线① 的参数适配 · [`import_graph`] 外部图谱入库 ·
//!   [`chat`] 主干一轮 · [`branch`] 支线操作 · [`inspect`] 读侧渲染 ·
//!   [`eval`] 迷你评测集（P5）。
//!
//! **编排不在这个目录**：线① 的阶段表与主流程在 [`crate::research`]，
//! 线②③ 在 [`crate::chat`] / [`crate::check`]；这里只把参数映射过去。
//!
//! 共用小件（stdout 事件出口 / 会话行号）在 crate 根的 [`crate::output`]，
//! 下面 re-export 一次，子命令里的 `super::{emit, brief}` 不必改路径。
//!
//! 分层纪律：事实源 = 会话事件流 JSONL（`runs/session-*.jsonl`）；
//! SQLite 11 张表是投影（见 `docs/db-schema.sql`），行为信号用 `event_seq` 指回事件流。

mod args;
mod branch;
mod calibrate;
mod chat;
mod check;
mod dispatch;
mod eval;
mod generate;
mod import_graph;
mod inspect;

pub(crate) use crate::output::{brief, emit};
pub use args::*;
pub use dispatch::run;
