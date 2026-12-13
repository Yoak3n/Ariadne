//! 写回 `[browser]` 表：无头浏览器可执行文件与单页渲染超时。
//!
//! `None` = 关闭渲染（删整张表，回到纯 HTTP 抓取）。可执行文件留空 = 自动探测
//! （`CHROME` 环境变量 → PATH 常见名），所以空值删除字段而不是写空串。

use std::path::Path;

use ariadne_agent::tools::web::render::{RenderConfig, MAX_TIMEOUT_SECS, MIN_TIMEOUT_SECS};

use crate::run::config::{doc, settings_status_at, SettingsStatus};

use super::active_config_path;

/// 保存渲染设置（`None` = 关闭）并返回新状态。
pub fn save_browser_settings(config: Option<&RenderConfig>) -> Result<SettingsStatus, String> {
    save_browser_settings_at(&active_config_path(), config)
}

/// 保存到指定路径（测试 / 显式路径复用）。
pub fn save_browser_settings_at(
    path: &Path,
    config: Option<&RenderConfig>,
) -> Result<SettingsStatus, String> {
    let mut doc = doc::read(path)?;
    match config {
        None => {
            doc.as_table_mut().remove("browser");
        }
        Some(config) => {
            let table = doc::table(&mut doc, "browser")?;
            match config
                .executable
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .and_then(|path| doc::text(&path))
            {
                Some(executable) => table["executable"] = toml_edit::value(executable),
                None => {
                    table.remove("executable");
                }
            }
            table["timeout_secs"] = toml_edit::value(
                config
                    .timeout_secs
                    .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS) as i64,
            );
        }
    }
    doc::write(path, &doc)?;
    settings_status_at(path)
}
