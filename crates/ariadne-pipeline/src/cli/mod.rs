//! `ariadne` CLI 调试台：跑管线（`generate`）、灌外部图谱（`import`）、
//! 聊（`chat` / `branch`）与查状态（`inspect`）。
//!
//! 本模块**只做声明与 re-export**（AGENTS.md「`mod.rs` 不写业务」）：
//! - [`args`] 参数声明（clap）；
//! - [`dispatch`] 命令名 → 实现函数的分派；
//! - [`util`] 共用的输出 / 读文件小工具；
//! - 其余同目录文件按职责一个流程一个文件：
//!   [`task`] 阶段任务消息 · [`generate`] 生成流程 · [`import_graph`] 外部图谱入库 ·
//!   [`chat`] 主干一轮 · [`branch`] 支线操作 · [`report`] 收尾报告 · [`inspect`] 读侧渲染。
//!
//! 分层纪律：事实源 = 会话事件流 JSONL（`runs/session-*.jsonl`）；
//! SQLite 11 张表是投影（见 `docs/db-schema.sql`），行为信号用 `event_seq` 指回事件流。

mod args;
mod branch;
mod calibrate;
mod chat;
mod check;
mod dispatch;
mod generate;
mod generate_build;
mod generate_stages;
mod import_graph;
mod inspect;
mod notes;
mod report;
mod task;
mod util;

pub use args::*;
pub use dispatch::run;
pub(crate) use util::{brief, emit, session_seq};
