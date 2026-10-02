//! 主干对话 IPC 命令（线②交流线）。
//!
//! 薄适配：解析库路径与 LLM 配置 → 调 core → 回 `ChatTurn`。
//! 注意这是**长耗时命令**（一次 LLM 往返），前端要按长任务处理。

use ariadne_pipeline::chat::trunk::ChatTurn;

use crate::config::llm::chat_llm_settings;
use crate::core::learning_chat;

use super::learning::resolve_db;

/// 主干陪伴 agent 跑一轮（`branch` 为支线 id 时在那条支线里说）。
#[tauri::command]
pub async fn learning_chat(
    db: Option<String>,
    domain: String,
    message: String,
    branch: Option<String>,
) -> Result<ChatTurn, String> {
    let db_path = resolve_db(db);
    let llm = chat_llm_settings()?;
    log::info!(
        "[chat] 主干一轮：领域={domain} 分支={:?} 库={}",
        branch,
        db_path.display()
    );
    let turn = learning_chat::chat(&db_path, &domain, &message, branch.as_deref(), llm).await?;
    log::info!(
        "[chat] 沉淀：卡片 {} / 待补 {} / 术语 {} / 门槛拒收 {}；不变量违规 {}",
        turn.cards,
        turn.pending,
        turn.terms,
        turn.rejections,
        turn.violations
    );
    Ok(turn)
}
