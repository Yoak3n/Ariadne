//! 设置页的只读状态：有效端点 / 模型、检索与渲染是否启用、配置文件位置。
//!
//! **不包含任何 API key**：设置页只显示「有没有配」，改 key 时留空表示保持原值。

use std::path::{Path, PathBuf};

use crate::run::llm::{FileConfig, DEFAULT_BASE_URL, DEFAULT_MODEL};

use super::active_config_path;

/// LLM 三项的有效值（缺省值已填入）。key 只报告是否配置。
#[derive(Debug)]
pub struct LlmStatus {
    /// 配置文件里已有非空 key。
    pub configured: bool,
    /// 有效端点（文件值或缺省值）。
    pub base_url: String,
    /// 有效模型（文件值或缺省值）。
    pub model: String,
}

/// `[search]` 的摘要（key 只给个数）。
#[derive(Debug)]
pub struct SearchSummary {
    /// `tavily` / `searxng`。
    pub backend: String,
    /// 端点（已去尾斜杠；tavily 缺省值已填入）。
    pub base_url: String,
    /// 已保存的 key 个数。
    pub key_count: usize,
    /// 每次检索返回条数。
    pub max_results: usize,
}

/// `[browser]` 的摘要。
#[derive(Debug)]
pub struct BrowserSummary {
    /// 指定浏览器路径；`None` = 自动探测。
    pub executable: Option<String>,
    /// 单页渲染总超时（秒）。
    pub timeout_secs: u64,
}

/// 设置页一次读到的全部状态。
#[derive(Debug)]
pub struct SettingsStatus {
    /// 实际读取 / 写入的配置文件。
    pub config_path: PathBuf,
    /// 配置文件当前是否存在。
    pub config_exists: bool,
    /// LLM 三项。
    pub llm: LlmStatus,
    /// 检索状态；表写错时给错误文案（不是「没配」）。
    pub search: Result<Option<SearchSummary>, String>,
    /// 渲染状态；表写错时给错误文案。
    pub browser: Result<Option<BrowserSummary>, String>,
}

/// 读当前生效配置的状态。
pub fn settings_status() -> Result<SettingsStatus, String> {
    settings_status_at(&active_config_path())
}

/// 读指定路径的状态（测试 / 显式路径复用）。
pub fn settings_status_at(path: &Path) -> Result<SettingsStatus, String> {
    let file = read_llm(path)?;
    let path_text = path.to_string_lossy();
    let search = crate::run::search::load(Some(path_text.as_ref())).map(|config| {
        config.map(|config| SearchSummary {
            backend: config.backend.id().to_string(),
            base_url: config.base_url,
            key_count: config.api_keys.len(),
            max_results: config.max_results,
        })
    });
    let browser = crate::run::browser::load(Some(path_text.as_ref())).map(|config| {
        config.map(|config| BrowserSummary {
            executable: config
                .executable
                .map(|path| path.to_string_lossy().to_string())
                .filter(|path| !path.trim().is_empty()),
            timeout_secs: config.timeout_secs,
        })
    });

    Ok(SettingsStatus {
        config_path: path.to_path_buf(),
        config_exists: path.exists(),
        llm: LlmStatus {
            configured: file
                .api_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty()),
            base_url: non_empty(file.base_url).unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            model: non_empty(file.model).unwrap_or_else(|| DEFAULT_MODEL.to_string()),
        },
        search,
        browser,
    })
}

fn read_llm(path: &Path) -> Result<FileConfig, String> {
    if !path.exists() {
        return Ok(FileConfig::default());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读取配置文件 {} 失败: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("解析配置文件 {} 失败: {e}", path.display()))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
