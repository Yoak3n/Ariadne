//! 主干对话（线②）的桌面端入口：把「库路径 + 会话目录」定好，转调管线 crate。
//!
//! 不碰 Tauri 句柄——要路径就收 `&Path`，所以能直接 `cargo test`。

use std::path::Path;

use ariadne_pipeline::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use ariadne_pipeline::run::approval::ApprovalContext;
use ariadne_pipeline::run::{ActivitySink, DeltaSink, LlmSettings, PhaseSink};

use crate::config::paths::chat_session_dir;

/// 一轮对话的宿主接线（事件出口 + 配置 + 审批）。
pub struct ChatUi {
    /// 正文增量出口。
    pub on_delta: Option<DeltaSink>,
    /// 过程活动出口。
    pub on_activity: Option<ActivitySink>,
    /// 换节进度出口（只有主线学习用；普通对话忽略）。
    pub on_phase: Option<PhaseSink>,
    /// 本地配置路径。
    pub config_path: Option<String>,
    /// 命令审批接线。
    pub approval: Option<ApprovalContext>,
}

/// 跑一轮主干对话（读状态 → 压摘要 → 一轮 → 沉淀回库）。
///
/// `branch` 为 `None` 即在主干说；否则在那条支线里说（支线对话不回流主干）。
/// `on_delta` / `on_activity` 给出时逐段转出去（由命令层转成事件；CLI 那条路传 `None`）。
pub async fn chat(
    db_path: &Path,
    domain: &str,
    message: &str,
    branch: Option<&str>,
    llm: LlmSettings,
    ui: ChatUi,
) -> Result<ChatTurn, String> {
    chat_turn(ChatRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: chat_session_dir(db_path, domain),
        message: message.to_string(),
        branch: branch.map(str::to_string),
        ask_term: None,
        llm,
        on_delta: ui.on_delta,
        on_activity: ui.on_activity,
        config_path: ui.config_path,
        approval: ui.approval,
        resume_turn: None,
    })
    .await
}

/// 术语追问：在**已经开好**的支线里自动问一句「这个术语是什么」——用户点了术语、
/// 库里又没有它的卡时走这条路，不需要自己敲问题。
///
/// 问题文本与「讲完落一张卡」的要求都在管线侧组装（`chat::term_ask`），
/// 这里只把「库路径 + 会话目录」定好；支线由调用方先开（先开再问，
/// 等待期的占位卡才落得进那一列）。
pub async fn ask_term(
    db_path: &Path,
    domain: &str,
    term: &str,
    branch: &str,
    llm: LlmSettings,
    ui: ChatUi,
) -> Result<ChatTurn, String> {
    chat_turn(ChatRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        session_dir: chat_session_dir(db_path, domain),
        // 可见的问题由 `chat::term_ask::question` 组装，这里留空
        message: String::new(),
        branch: Some(branch.to_string()),
        ask_term: Some(term.to_string()),
        llm,
        on_delta: ui.on_delta,
        on_activity: ui.on_activity,
        config_path: ui.config_path,
        approval: ui.approval,
        resume_turn: None,
    })
    .await
}
