//! 模型设置 IPC：设置页的读 / 写 / 连接测试。
//!
//! 薄适配：路径与 TOML 细节在 [`crate::config::settings`]，连接测试在管线的
//! `run::test_connection`——这里不写配置解析，也不碰 HTTP。

use crate::config::{llm, settings};

/// 当前配置状态（不含 key 本身）。
#[tauri::command]
pub fn settings_status() -> Result<settings::SettingsStatus, String> {
    settings::status()
}

/// 保存 LLM 三项；`api_key` 为空表示保持现有 key。
#[tauri::command]
pub fn settings_save(
    api_key: String,
    base_url: String,
    model: String,
) -> Result<settings::SettingsStatus, String> {
    settings::save(&api_key, &base_url, &model)
}

/// 用已保存的配置发一句最小请求，验证端点 / key / 模型。
#[tauri::command]
pub async fn settings_test() -> Result<(), String> {
    let settings = llm::chat_llm_settings()?;
    ariadne_pipeline::run::test_connection(&settings).await
}
