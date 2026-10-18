//! 主线学习 IPC 命令（线②）：开始某一节 / 推进下一节。
//!
//! 薄适配：取库路径与 LLM 配置 → 调 core → 回 `SectionTurn`。
//! 两条都是**长耗时命令**（一次收束提炼 + 一次教学轮），前端按长任务处理；
//! 等待期间经三个旁路事件报进度：`chat://phase`（收束到第几层 / 开始生成）、
//! `chat://delta`（教学轮正文逐段到达）与 `chat://activity`（教学轮的思考与工具往返）。

use ariadne_pipeline::chat::section::SectionTurn;
use tauri::AppHandle;

use crate::commands::chat_stream::{activity_sink, delta_sink, phase_sink};
use crate::config::llm::chat_llm_settings;
use crate::config::paths;
use crate::core::learning_section;

/// 开始学习指定节点（在主线开讲该节；本节已有互动则先收束）。
#[tauri::command]
pub async fn learning_section_start(
    app: AppHandle,
    domain: String,
    node_id: String,
) -> Result<SectionTurn, String> {
    let db_path = paths::state_db_path();
    let llm = chat_llm_settings()?;
    log::info!(
        "[section] 开始学习：领域={domain} 节点={node_id} 库={}",
        db_path.display()
    );
    let turn = learning_section::start(
        &db_path,
        &domain,
        &node_id,
        llm,
        Some(delta_sink(&app)),
        Some(activity_sink(&app)),
        Some(phase_sink(&app)),
    )
    .await?;
    log::info!(
        "[section] 开讲「{}」；收束 {} 字 / 折叠 {} 条",
        turn.label,
        turn.converge.as_ref().map_or(0, |t| t.chars().count()),
        turn.folded
    );
    Ok(turn)
}

/// 推进到下一节（按阅读序；到末端返回错误文案「已是最后一节」）。
#[tauri::command]
pub async fn learning_section_next(app: AppHandle, domain: String) -> Result<SectionTurn, String> {
    let db_path = paths::state_db_path();
    let llm = chat_llm_settings()?;
    log::info!("[section] 下一节：领域={domain} 库={}", db_path.display());
    let turn = learning_section::next(
        &db_path,
        &domain,
        llm,
        Some(delta_sink(&app)),
        Some(activity_sink(&app)),
        Some(phase_sink(&app)),
    )
    .await?;
    log::info!(
        "[section] 开讲下一节「{}」；收束 {} 字 / 折叠 {} 条",
        turn.label,
        turn.converge.as_ref().map_or(0, |t| t.chars().count()),
        turn.folded
    );
    Ok(turn)
}
