//! 主线学习 IPC 命令（线②）：开始某一节 / 推进下一节 / 重试本节。
//!
//! 薄适配：取库路径与 LLM 配置 → 调 core → 回 `SectionTurn`。
//! 三条都是**长耗时命令**（一次收束提炼 + 一次教学轮），前端按长任务处理；
//! 等待期间经三个旁路事件报进度：`chat://phase`（收束到第几层 / 开始生成）、
//! `chat://delta`（教学轮正文逐段到达）与 `chat://activity`（教学轮的思考与工具往返）。

use ariadne_pipeline::chat::section::SectionTurn;
use tauri::AppHandle;

use crate::commands::chat_stream::{activity_sink, delta_sink, phase_sink};
use crate::commands::learning_approval;
use crate::config::llm::{chat_llm_settings, config_candidates};
use crate::config::paths;
use crate::core::learning_chat::ChatUi;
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
    let config_path = config_candidates()
        .into_iter()
        .find(|path| path.exists())
        .map(|path| path.display().to_string());
    let turn = learning_section::start(
        &db_path,
        &domain,
        &node_id,
        llm,
        ChatUi {
            on_delta: Some(delta_sink(&app)),
            on_activity: Some(activity_sink(&app)),
            on_phase: Some(phase_sink(&app)),
            config_path,
            approval: Some(learning_approval::context(&app)),
        },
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
    let config_path = config_candidates()
        .into_iter()
        .find(|path| path.exists())
        .map(|path| path.display().to_string());
    let turn = learning_section::next(
        &db_path,
        &domain,
        llm,
        ChatUi {
            on_delta: Some(delta_sink(&app)),
            on_activity: Some(activity_sink(&app)),
            on_phase: Some(phase_sink(&app)),
            config_path,
            approval: Some(learning_approval::context(&app)),
        },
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

/// 重试当前这一节（只重跑开讲轮；上一轮失败时用）。
///
/// 不重收束、不推进节点、不动生命周期——那些副作用上一轮已经做过了。
#[tauri::command]
pub async fn learning_section_retry(app: AppHandle, domain: String) -> Result<SectionTurn, String> {
    let db_path = paths::state_db_path();
    let llm = chat_llm_settings()?;
    log::info!("[section] 重试本节：领域={domain} 库={}", db_path.display());
    let config_path = config_candidates()
        .into_iter()
        .find(|path| path.exists())
        .map(|path| path.display().to_string());
    let turn = learning_section::retry(
        &db_path,
        &domain,
        llm,
        ChatUi {
            on_delta: Some(delta_sink(&app)),
            on_activity: Some(activity_sink(&app)),
            on_phase: Some(phase_sink(&app)),
            config_path,
            approval: Some(learning_approval::context(&app)),
        },
    )
    .await?;
    log::info!("[section] 重试开讲「{}」完成", turn.label);
    Ok(turn)
}
