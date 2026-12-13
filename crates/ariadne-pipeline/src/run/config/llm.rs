//! 写回 LLM 三项：`api_key` / `base_url` / `model`，其余字段与注释原样保留。
//!
//! 空 key 表示「保持现有 key」（设置页不回显旧 key）；文件写坏时只有填了新 key
//! 才备份后重写，否则报错让人先修文件——不静默丢用户内容。

use std::path::Path;

use toml_edit::{Document, Item};

use crate::run::config::{doc, settings_status_at, SettingsStatus};

use super::active_config_path;

/// 保存 LLM 三项并返回新状态。
pub fn save_llm_settings(
    api_key: &str,
    base_url: &str,
    model: &str,
) -> Result<SettingsStatus, String> {
    save_llm_settings_at(&active_config_path(), api_key, base_url, model)
}

/// 保存到指定路径（测试 / 显式路径复用）。
pub fn save_llm_settings_at(
    path: &Path,
    api_key: &str,
    base_url: &str,
    model: &str,
) -> Result<SettingsStatus, String> {
    let key = api_key.trim();
    let mut doc = match doc::read(path) {
        Ok(doc) => doc,
        Err(error) if key.is_empty() => {
            return Err(format!("{error}；请填写 API Key 后再保存"));
        }
        Err(_) => {
            doc::backup(path);
            Document::new()
        }
    };

    let existing = doc
        .get("api_key")
        .and_then(Item::as_str)
        .is_some_and(|value| !value.trim().is_empty());
    if key.is_empty() && !existing {
        return Err("API Key 不能为空".to_string());
    }
    if !key.is_empty() {
        doc["api_key"] = toml_edit::value(key);
    }
    doc::set_top(&mut doc, "base_url", Some(base_url));
    doc::set_top(&mut doc, "model", Some(model));

    doc::write(path, &doc)?;
    settings_status_at(path)
}
