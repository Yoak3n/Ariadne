//! 主线学习（开始某一节 / 下一节）的桌面端入口：把「库路径 + 会话目录」定好，转调管线 crate。
//!
//! 与 [`crate::core::learning_chat`] 同层同形；两条命令共用管线里的 [`section_turn`]
//! （收束 → 定位置 → 主线开讲）。

use std::path::Path;

use ariadne_pipeline::chat::section::{section_turn, SectionRequest, SectionTarget, SectionTurn};
use ariadne_pipeline::run::LlmSettings;

use crate::config::paths::chat_session_dir;
use crate::core::learning_chat::ChatUi;

/// 开始学习某个节点（在主线开讲该节）。
pub async fn start(
    db_path: &Path,
    domain: &str,
    node_id: &str,
    llm: LlmSettings,
    ui: ChatUi,
) -> Result<SectionTurn, String> {
    section_turn(SectionRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: chat_session_dir(db_path, domain),
        target: SectionTarget::Start(node_id.to_string()),
        llm,
        on_delta: ui.on_delta,
        on_activity: ui.on_activity,
        on_phase: ui.on_phase,
        config_path: ui.config_path,
        approval: ui.approval,
    })
    .await
}

/// 推进到下一节（按阅读序；到末端返回「已是最后一节」）。
pub async fn next(
    db_path: &Path,
    domain: &str,
    llm: LlmSettings,
    ui: ChatUi,
) -> Result<SectionTurn, String> {
    section_turn(SectionRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: chat_session_dir(db_path, domain),
        target: SectionTarget::Next,
        llm,
        on_delta: ui.on_delta,
        on_activity: ui.on_activity,
        on_phase: ui.on_phase,
        config_path: ui.config_path,
        approval: ui.approval,
    })
    .await
}

/// 重试当前这一节的开讲轮（失败恢复）：不重收束、不推进节点、不动生命周期。
pub async fn retry(
    db_path: &Path,
    domain: &str,
    llm: LlmSettings,
    ui: ChatUi,
) -> Result<SectionTurn, String> {
    section_turn(SectionRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: chat_session_dir(db_path, domain),
        target: SectionTarget::Retry,
        llm,
        on_delta: ui.on_delta,
        on_activity: ui.on_activity,
        on_phase: ui.on_phase,
        config_path: ui.config_path,
        approval: ui.approval,
    })
    .await
}
