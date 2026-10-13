//! 检索后端设置：`ariadne.local.toml` 的 `[search]` 表（与 LLM 同一个本地配置文件）。
//!
//! 三条口径：
//! - **没有 `[search]` 表 = 不挂检索工具**（能力不存在，而不是挂一个永远报错的工具）；
//! - **写了但写错 = 启动即报错**（不要静默降级成「没有检索」，那样模型会以为网上查不到）；
//! - key 与 LLM 一样**不走环境变量**，只从本地配置文件来（不进 shell 历史 / 进程环境）。
//!
//! ```toml
//! [search]
//! backend = "tavily"                   # tavily（托管 API，多 key 轮转）| searxng（自建）
//! base_url = "https://api.tavily.com"  # searxng 必填；tavily 缺省 https://api.tavily.com
//! api_key = "tvly-…"                   # tavily 必填；api_keys = [...] 与它合并去重（多 key 轮转）
//! max_results = 8                      # 缺省 8，上限 20
//! ```

use serde::Deserialize;

use ariadne_agent::tools::web::search::{SearchBackend, SearchConfig};

use crate::run::DEFAULT_CONFIG_FILE;

/// 缺省返回条数。
pub const DEFAULT_MAX_RESULTS: usize = 8;
/// 条数硬上限。
pub const MAX_RESULTS: usize = 20;
/// Tavily 缺省端点。
pub const TAVILY_BASE_URL: &str = "https://api.tavily.com";

/// 本地配置文件里与检索有关的部分（其余字段由 `llm.rs` 各读各的，互不影响）。
#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    #[serde(default)]
    search: Option<SearchFile>,
}

/// `[search]` 表。
#[derive(Debug, Deserialize)]
struct SearchFile {
    #[serde(default)]
    backend: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    api_keys: Option<Vec<String>>,
    #[serde(default)]
    max_results: Option<u32>,
}

/// 去空白；空串按「没给」处理。
fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 读检索设置：无表 / 无文件 → `Ok(None)`；表写错 → `Err`。
pub fn load(config_path: Option<&str>) -> Result<Option<SearchConfig>, String> {
    let path = config_path.unwrap_or(DEFAULT_CONFIG_FILE);
    if !std::path::Path::new(path).exists() {
        return Ok(None);
    }
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("读取配置文件 {path} 失败: {e}"))?;
    let file: FileConfig =
        toml::from_str(&text).map_err(|e| format!("解析配置文件 {path} 失败: {e}"))?;
    let Some(section) = file.search else {
        return Ok(None);
    };

    let raw_backend = clean(section.backend).unwrap_or_default();
    if raw_backend.is_empty() {
        return Err(format!(
            "配置文件 {path} 的 [search] 缺少 backend（可选 searxng | tavily）"
        ));
    }
    let backend = SearchBackend::parse(&raw_backend).ok_or_else(|| {
        format!(
            "配置文件 {path} 的 [search] backend「{raw_backend}」不认识（可选 searxng | tavily）"
        )
    })?;

    let base_url = clean(section.base_url);
    let api_keys = collect_keys(section.api_key, section.api_keys.unwrap_or_default());
    let (base_url, api_keys) = match backend {
        SearchBackend::Searxng => {
            let base = base_url.ok_or_else(|| {
                format!("配置文件 {path} 的 [search] backend=searxng 需要 base_url（自建实例地址）")
            })?;
            (base, Vec::new())
        }
        SearchBackend::Tavily => {
            if api_keys.is_empty() {
                return Err(format!(
                    "配置文件 {path} 的 [search] backend=tavily 需要 api_key（单个）或 api_keys（列表，多 key 轮转摊配额）"
                ));
            }
            (
                base_url.unwrap_or_else(|| TAVILY_BASE_URL.to_string()),
                api_keys,
            )
        }
    };

    let max_results = section
        .max_results
        .map(|n| n as usize)
        .unwrap_or(DEFAULT_MAX_RESULTS)
        .clamp(1, MAX_RESULTS);

    Ok(Some(SearchConfig {
        backend,
        base_url: base_url.trim_end_matches('/').to_string(),
        api_keys,
        max_results,
    }))
}

/// `api_key`（单个，向后兼容）与 `api_keys`（列表）合并去重；空串丢弃。
fn collect_keys(single: Option<String>, list: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    single
        .into_iter()
        .chain(list)
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty() && seen.insert(key.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp_config(name: &str, body: &str) -> String {
        let path =
            std::env::temp_dir().join(format!("ariadne-search-{}-{name}.toml", std::process::id()));
        std::fs::write(&path, body).unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn no_file_or_no_section_means_no_search_tool() {
        assert!(load(Some("/definitely/not/here.toml")).unwrap().is_none());
        let path = write_temp_config("no-search", "api_key = \"sk-x\"\n");
        assert!(
            load(Some(&path)).unwrap().is_none(),
            "没有 [search] 表 = 不挂工具"
        );
    }

    #[test]
    fn searxng_needs_base_url_and_needs_no_key() {
        let path = write_temp_config(
            "searxng",
            "[search]\nbackend = \"searxng\"\nbase_url = \"http://127.0.0.1:8080/\"\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(config.backend, SearchBackend::Searxng);
        assert_eq!(config.base_url, "http://127.0.0.1:8080", "尾斜杠去掉");
        assert!(config.api_keys.is_empty());
        assert_eq!(config.max_results, DEFAULT_MAX_RESULTS);

        let bad = write_temp_config("searxng-bad", "[search]\nbackend = \"searxng\"\n");
        assert!(load(Some(&bad)).is_err(), "缺 base_url 要报错，不静默降级");
    }

    #[test]
    fn tavily_defaults_base_url_and_requires_key() {
        let path = write_temp_config(
            "tavily",
            "[search]\nbackend = \"tavily\"\napi_key = \"tvly-x\"\nmax_results = 999\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(config.base_url, TAVILY_BASE_URL);
        assert_eq!(config.api_keys, vec!["tvly-x"]);
        assert_eq!(config.max_results, MAX_RESULTS, "条数被夹到上限");

        let bad = write_temp_config("tavily-bad", "[search]\nbackend = \"tavily\"\n");
        assert!(load(Some(&bad)).is_err());
    }

    #[test]
    fn api_key_and_api_keys_merge_with_dedup() {
        let path = write_temp_config(
            "multi",
            "[search]\nbackend = \"tavily\"\napi_key = \"tvly-a\"\napi_keys = [\"tvly-a\", \"tvly-b\", \" \"]\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(
            config.api_keys,
            vec!["tvly-a", "tvly-b"],
            "单 key 与列表合并去重，空白丢弃"
        );

        // 只有列表也行
        let path = write_temp_config(
            "list-only",
            "[search]\nbackend = \"tavily\"\napi_keys = [\"tvly-a\", \"tvly-b\"]\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(config.api_keys, vec!["tvly-a", "tvly-b"]);
    }

    #[test]
    fn unknown_backend_is_an_error() {
        let path = write_temp_config("unknown", "[search]\nbackend = \"bing\"\n");
        let error = load(Some(&path)).unwrap_err();
        assert!(error.contains("backend"), "{error}");
    }

    #[test]
    fn llm_fields_in_the_same_file_do_not_break_search_parsing() {
        let path = write_temp_config(
            "mixed",
            "api_key = \"sk-llm\"\nmodel = \"m\"\n\n[search]\nbackend = \"searxng\"\nbase_url = \"http://127.0.0.1:8080\"\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(config.backend, SearchBackend::Searxng);
        // 同一个文件，LLM 侧照样能解析（两边各自读，互不影响）
        assert!(crate::run::LlmSettings::resolve(crate::run::LlmArgs {
            config: Some(path),
            ..Default::default()
        })
        .is_ok());
    }
}
