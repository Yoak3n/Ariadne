//! 写回 `[search]` 表：后端 / 端点 / key（单 key 写 `api_key`，多 key 写 `api_keys`）/ 条数。
//!
//! `None` = 关闭检索（删整张表，能力不存在而不是挂一个报错的工具）。写前先按
//! `run::search::load` 同一套规则校验，坏配置不会落盘。

use std::collections::HashSet;
use std::path::Path;

use ariadne_agent::tools::web::search::{SearchBackend, SearchConfig};

use crate::run::config::{doc, settings_status_at, SettingsStatus};
use crate::run::search::{MAX_RESULTS, TAVILY_BASE_URL};

use super::active_config_path;

/// 保存检索设置（`None` = 关闭）并返回新状态。
pub fn save_search_settings(config: Option<&SearchConfig>) -> Result<SettingsStatus, String> {
    save_search_settings_at(&active_config_path(), config)
}

/// 保存到指定路径（测试 / 显式路径复用）。
pub fn save_search_settings_at(
    path: &Path,
    config: Option<&SearchConfig>,
) -> Result<SettingsStatus, String> {
    let mut doc = doc::read(path)?;
    match config {
        None => {
            doc.as_table_mut().remove("search");
        }
        Some(config) => {
            let keys = clean_keys(&config.api_keys);
            let base_url = config.base_url.trim().trim_end_matches('/');
            validate(config.backend, base_url, &keys)?;

            let table = doc::table(&mut doc, "search")?;
            table["backend"] = toml_edit::value(config.backend.id());
            // 先清掉与当前后端无关的旧字段，避免切换后端后残留。
            table.remove("api_key");
            table.remove("api_keys");
            table.remove("base_url");
            match config.backend {
                SearchBackend::Searxng => {
                    table["base_url"] = toml_edit::value(base_url);
                }
                SearchBackend::Tavily => {
                    if !base_url.is_empty() && base_url != TAVILY_BASE_URL {
                        table["base_url"] = toml_edit::value(base_url);
                    }
                    if keys.len() == 1 {
                        table["api_key"] = toml_edit::value(keys[0].as_str());
                    } else {
                        table["api_keys"] = toml_edit::value(doc::array(&keys));
                    }
                }
            }
            table["max_results"] =
                toml_edit::value(config.max_results.clamp(1, MAX_RESULTS) as i64);
        }
    }
    doc::write(path, &doc)?;
    settings_status_at(path)
}

fn validate(backend: SearchBackend, base_url: &str, keys: &[String]) -> Result<(), String> {
    match backend {
        SearchBackend::Searxng if base_url.is_empty() => {
            Err("SearXNG 需要实例地址（base_url）".to_string())
        }
        SearchBackend::Tavily if keys.is_empty() => Err("Tavily 至少需要一个 API Key".to_string()),
        _ => Ok(()),
    }
}

/// 去空白、丢空串、按原顺序去重（与 `run::search` 读侧口径一致）。
fn clean_keys(keys: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    keys.iter()
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty() && seen.insert(key.clone()))
        .collect()
}
