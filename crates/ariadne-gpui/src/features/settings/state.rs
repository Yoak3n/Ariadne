//! 设置页的纯逻辑：输入解析、检索配置组装、提示消息。
//!
//! 不碰 gpui 实体与文件 IO——视图只把输入框里的字符串带进来，结果再投影回界面。

use ariadne_pipeline::run::{
    SearchBackend, SearchConfig, DEFAULT_MAX_RESULTS, DEFAULT_TIMEOUT_SECS, MAX_RESULTS,
    MAX_TIMEOUT_SECS, MIN_TIMEOUT_SECS,
};

/// 一节操作的结果提示。
#[derive(Clone)]
pub struct Notice {
    /// 成功为 true（绿色），失败为 false（红色）。
    pub ok: bool,
    /// 给用户看的一句话。
    pub text: String,
}

impl Notice {
    /// 成功提示。
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            ok: true,
            text: text.into(),
        }
    }

    /// 失败提示。
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
        }
    }
}

/// 返回条数：空 = 缺省 8；非数字与 0 报错；超过上限夹到 20。
pub fn parse_max_results(raw: &str) -> Result<usize, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(DEFAULT_MAX_RESULTS);
    }
    let value: usize = raw
        .parse()
        .map_err(|_| format!("返回条数要填 1–{MAX_RESULTS} 的数字"))?;
    if value == 0 {
        return Err(format!("返回条数要填 1–{MAX_RESULTS} 的数字"));
    }
    Ok(value.min(MAX_RESULTS))
}

/// 单页渲染超时：空 = 缺省 45 秒；非数字与 0 报错；超出 5–300 夹到边界。
pub fn parse_timeout(raw: &str) -> Result<u64, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(DEFAULT_TIMEOUT_SECS);
    }
    let value: u64 = raw
        .parse()
        .map_err(|_| format!("超时要填 {MIN_TIMEOUT_SECS}–{MAX_TIMEOUT_SECS} 秒"))?;
    if value == 0 {
        return Err(format!("超时要填 {MIN_TIMEOUT_SECS}–{MAX_TIMEOUT_SECS} 秒"));
    }
    Ok(value.clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS))
}

/// 多个 key：逗号（中英文）或换行分隔，去空白、按原顺序去重。
pub fn split_keys(raw: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    raw.split([',', '，', '\n', '\r'])
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty() && seen.insert(key.clone()))
        .collect()
}

/// 组装检索设置：`None` = 关闭；key 输入为空时沿用已保存的 keys（留空保持不变）。
pub fn build_search(
    backend: Option<SearchBackend>,
    base_url: &str,
    keys_text: &str,
    existing_keys: &[String],
    max_raw: &str,
) -> Result<Option<SearchConfig>, String> {
    let Some(backend) = backend else {
        return Ok(None);
    };
    let keys = split_keys(keys_text);
    let keys = match backend {
        SearchBackend::Searxng => Vec::new(),
        SearchBackend::Tavily if keys.is_empty() => existing_keys.to_vec(),
        SearchBackend::Tavily => keys,
    };
    Ok(Some(SearchConfig {
        backend,
        base_url: base_url.trim().trim_end_matches('/').to_string(),
        api_keys: keys,
        max_results: parse_max_results(max_raw)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_results_defaults_errors_and_clamps() {
        assert_eq!(parse_max_results(""), Ok(DEFAULT_MAX_RESULTS));
        assert_eq!(parse_max_results(" 5 "), Ok(5));
        assert_eq!(parse_max_results("999"), Ok(MAX_RESULTS));
        assert!(parse_max_results("0").is_err());
        assert!(parse_max_results("abc").is_err());
    }

    #[test]
    fn timeout_defaults_errors_and_clamps() {
        assert_eq!(parse_timeout(""), Ok(DEFAULT_TIMEOUT_SECS));
        assert_eq!(parse_timeout("60"), Ok(60));
        assert_eq!(parse_timeout("9999"), Ok(MAX_TIMEOUT_SECS));
        assert!(parse_timeout("0").is_err());
        assert!(parse_timeout("abc").is_err());
    }

    #[test]
    fn keys_split_dedup_and_ignore_blank() {
        assert_eq!(
            split_keys("tvly-a, tvly-b\n tvly-a ，\n"),
            vec!["tvly-a", "tvly-b"]
        );
        assert!(split_keys(" \n , ").is_empty());
    }

    #[test]
    fn off_means_none() {
        assert!(build_search(None, "", "", &[], "8").unwrap().is_none());
    }

    #[test]
    fn empty_key_input_keeps_existing_keys() {
        let config = build_search(
            Some(SearchBackend::Tavily),
            " https://example.com/ ",
            "",
            &["tvly-old".to_string()],
            "",
        )
        .unwrap()
        .unwrap();
        assert_eq!(config.base_url, "https://example.com");
        assert_eq!(config.api_keys, vec!["tvly-old"]);
        assert_eq!(config.max_results, DEFAULT_MAX_RESULTS);
    }

    #[test]
    fn typed_keys_override_existing() {
        let config = build_search(
            Some(SearchBackend::Tavily),
            "",
            "tvly-new",
            &["tvly-old".to_string()],
            "12",
        )
        .unwrap()
        .unwrap();
        assert_eq!(config.api_keys, vec!["tvly-new"]);
        assert_eq!(config.max_results, 12);
    }

    #[test]
    fn searxng_ignores_typed_keys() {
        let config = build_search(
            Some(SearchBackend::Searxng),
            "http://127.0.0.1:8080",
            "should-not-be-used",
            &[],
            "",
        )
        .unwrap()
        .unwrap();
        assert!(config.api_keys.is_empty());
        assert_eq!(config.backend, SearchBackend::Searxng);
    }
}
