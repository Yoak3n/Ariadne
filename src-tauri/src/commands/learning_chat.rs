//! 支线对话 IPC 命令（线②交流线）。
//!
//! 薄适配：取库路径与 LLM 配置 → 调 core → 回 `ChatTurn`。
//! **主线不开放用户自定义消息**（课程推进不陪聊）：没有 `branch` 直接拒绝——
//! 要问要答，先在某轮点「分支」开一条支线再发。
//! 注意这是**长耗时命令**（一次 LLM 往返），前端要按长任务处理。

use ariadne_pipeline::chat::trunk::ChatTurn;
use tauri::AppHandle;

use crate::commands::chat_stream::delta_sink;
use crate::config::llm::chat_llm_settings;
use crate::config::paths;
use crate::core::learning_chat;

/// 在支线里跑一轮（`branch` 必给：主线不接受用户消息）。
///
/// 正文经 `chat://delta` 逐段推给前端（等待期间的实时显示）；返回值仍是完整一轮。
#[tauri::command]
pub async fn learning_chat(
    app: AppHandle,
    domain: String,
    message: String,
    branch: Option<String>,
) -> Result<ChatTurn, String> {
    let Some(branch) = branch else {
        return Err("主线不开放输入——请在某轮点「分支」，在那条支线里问".to_string());
    };
    let db_path = paths::state_db_path();
    let llm = chat_llm_settings()?;
    log::info!(
        "[chat] 支线一轮：领域={domain} 分支={branch} 库={}",
        db_path.display()
    );
    let turn = learning_chat::chat(
        &db_path,
        &domain,
        &message,
        Some(&branch),
        llm,
        Some(delta_sink(&app)),
    )
    .await?;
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
