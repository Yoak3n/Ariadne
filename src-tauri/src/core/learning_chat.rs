//! 主干对话（线②）的桌面端入口：把「库路径 + 会话目录」定好，转调管线 crate。
//!
//! 不碰 Tauri 句柄——要路径就收 `&Path`，所以能直接 `cargo test`。

use std::path::Path;

use ariadne_pipeline::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use ariadne_pipeline::run::{DeltaSink, LlmSettings};

use crate::config::paths::chat_session_dir;

/// 跑一轮主干对话（读状态 → 压摘要 → 一轮 → 沉淀回库）。
///
/// `branch` 为 `None` 即在主干说；否则在那条支线里说（支线对话不回流主干）。
/// `on_delta` 给出时正文增量逐段转出去（由命令层转成事件；CLI 那条路传 `None`）。
pub async fn chat(
    db_path: &Path,
    domain: &str,
    message: &str,
    branch: Option<&str>,
    llm: LlmSettings,
    on_delta: Option<DeltaSink>,
) -> Result<ChatTurn, String> {
    chat_turn(ChatRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: chat_session_dir(db_path, domain),
        message: message.to_string(),
        branch: branch.map(str::to_string),
        llm,
        on_delta,
    })
    .await
}
