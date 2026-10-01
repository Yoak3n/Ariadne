//! 主干对话（线②）的桌面端入口：把「库路径 + 会话目录」定好，转调管线 crate。
//!
//! 不碰 Tauri 句柄——要路径就收 `&Path`，所以能直接 `cargo test`。

use std::path::{Path, PathBuf};

use ariadne_pipeline::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use ariadne_pipeline::llm::LlmSettings;

/// 主干会话目录：与状态库同目录的 `chat-<领域>/`（便于整包搬走）。
pub fn session_dir(db_path: &Path, domain: &str) -> PathBuf {
    // 裸文件名（`state.db`）的 parent 是空路径而不是 None，显式兜底到当前目录
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    base.join(format!("chat-{domain}"))
}

/// 跑一轮主干对话（读状态 → 压摘要 → 一轮 → 沉淀回库）。
pub async fn chat(
    db_path: &Path,
    domain: &str,
    message: &str,
    llm: LlmSettings,
) -> Result<ChatTurn, String> {
    chat_turn(ChatRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: session_dir(db_path, domain),
        message: message.to_string(),
        llm,
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_dir_sits_beside_the_state_db() {
        let dir = session_dir(Path::new("runs/state-Python.db"), "Python");
        assert_eq!(dir, PathBuf::from("runs").join("chat-Python"));
    }

    #[test]
    fn session_dir_without_parent_falls_back_to_cwd() {
        let dir = session_dir(Path::new("state.db"), "Rust");
        assert_eq!(dir, PathBuf::from(".").join("chat-Rust"));
    }
}
