//! Ariadne 初始图谱生成管线（0.1.0 MVP：线①）。
//!
//! 分层：cos-rs（运行时，依赖库嵌入）→ 本管线 crate（五阶段 + 领域工具）→ CLI 调试台。
//! 分层纪律：事实源 = SessionEvent JSONL（含 branch/parent 指针）；
//! SQLite 四表 + 卡片表是投影（见 `docs/db-schema.sql`）。

pub mod calibration;
pub mod chat;
pub mod check;
pub mod cli;
pub mod db;
pub mod graph;
pub mod llm;
pub mod pipeline;
pub mod prompts;
pub mod store;
pub mod tools;
