//! 能力层（`ariadne-agent`）IPC 命令：列出有哪些现成 agent 画像与各自工具面。
//!
//! 薄适配：只做调用与类型转换，逻辑在 [`crate::core::agent_profiles`]。

use crate::core::agent_profiles::{self, AgentProfileInfo};

/// 列出能力层内置的 agent 画像（名字 + 说明 + 工具面）。
#[tauri::command]
pub fn agent_profiles() -> Vec<AgentProfileInfo> {
    agent_profiles::agent_profiles()
}
