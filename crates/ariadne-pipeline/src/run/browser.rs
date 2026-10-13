//! 无头浏览器渲染设置：`ariadne.local.toml` 的 `[browser]` 表（与 LLM / `[search]` 同一个文件）。
//!
//! 口径与 `[search]` 一致：
//! - **没有 `[browser]` 表 = 不启用渲染**（纯 HTTP 抓取，现状不变；能力不存在而不是坏能力）；
//! - **配了但浏览器不在场 = 启动即报错**（`Renderer::new` 解析时炸出来，不等到第一次抓取）；
//! - 配了之后 `fetch_source` / `fetch_url` / `crawl` 全部先经浏览器渲染，失败回退纯 HTTP
//!   并在正文显式注明。
//!
//! ```toml
//! [browser]
//! executable = "/usr/bin/chromium"   # 可省：CHROME 环境变量 → PATH 常见名自动探测
//! timeout_secs = 45                  # 可省：单页渲染总超时，缺省 45（5..=300）
//! ```

use std::path::PathBuf;

use serde::Deserialize;

use ariadne_agent::tools::web::render::{
    RenderConfig, DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS, MIN_TIMEOUT_SECS,
};

use crate::run::DEFAULT_CONFIG_FILE;

/// 本地配置文件里与浏览器渲染有关的部分（其余字段各读各的，互不影响）。
#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    #[serde(default)]
    browser: Option<BrowserFile>,
}

/// `[browser]` 表。
#[derive(Debug, Deserialize)]
struct BrowserFile {
    #[serde(default)]
    executable: Option<String>,
    #[serde(default)]
    timeout_secs: Option<u64>,
}

/// 去空白；空串按「没给」处理。
fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 读渲染设置：无表 / 无文件 → `Ok(None)`；表写错 → `Err`。
///
/// `executable` 的存在性检查在 `Renderer::new`（启动即报错），这里只透传。
pub fn load(config_path: Option<&str>) -> Result<Option<RenderConfig>, String> {
    let path = config_path.unwrap_or(DEFAULT_CONFIG_FILE);
    if !std::path::Path::new(path).exists() {
        return Ok(None);
    }
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("读取配置文件 {path} 失败: {e}"))?;
    let file: FileConfig =
        toml::from_str(&text).map_err(|e| format!("解析配置文件 {path} 失败: {e}"))?;
    let Some(section) = file.browser else {
        return Ok(None);
    };

    Ok(Some(RenderConfig {
        executable: clean(section.executable).map(PathBuf::from),
        timeout_secs: section
            .timeout_secs
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp_config(name: &str, body: &str) -> String {
        let path = std::env::temp_dir().join(format!(
            "ariadne-browser-{}-{name}.toml",
            std::process::id()
        ));
        std::fs::write(&path, body).unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn no_file_or_no_section_means_no_renderer() {
        assert!(load(Some("/definitely/not/here.toml")).unwrap().is_none());
        let path = write_temp_config("no-browser", "api_key = \"sk-x\"\n");
        assert!(
            load(Some(&path)).unwrap().is_none(),
            "没有 [browser] 表 = 不启用渲染"
        );
    }

    #[test]
    fn section_defaults_timeout_and_keeps_executable() {
        let path = write_temp_config(
            "defaults",
            "[browser]\nexecutable = \"/usr/bin/chromium\"\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(
            config.executable.as_deref(),
            Some(std::path::Path::new("/usr/bin/chromium"))
        );
        assert_eq!(config.timeout_secs, DEFAULT_TIMEOUT_SECS);
    }

    #[test]
    fn timeout_is_clamped_and_blank_executable_means_discovery() {
        let path = write_temp_config(
            "clamp",
            "[browser]\nexecutable = \"  \"\ntimeout_secs = 9999\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(
            config.executable, None,
            "空白 executable 按没给处理，走自动探测"
        );
        assert_eq!(config.timeout_secs, MAX_TIMEOUT_SECS, "超时被夹到上限");

        let path = write_temp_config("clamp-low", "[browser]\ntimeout_secs = 0\n");
        assert_eq!(
            load(Some(&path)).unwrap().unwrap().timeout_secs,
            MIN_TIMEOUT_SECS
        );
    }

    #[test]
    fn search_and_llm_fields_in_the_same_file_do_not_break_browser_parsing() {
        let path = write_temp_config(
            "mixed",
            "api_key = \"sk-llm\"\n\n[search]\nbackend = \"searxng\"\nbase_url = \"http://127.0.0.1:8080\"\n\n[browser]\nexecutable = \"/usr/bin/chromium\"\n",
        );
        let config = load(Some(&path)).unwrap().unwrap();
        assert_eq!(
            config.executable.as_deref(),
            Some(std::path::Path::new("/usr/bin/chromium"))
        );
        // 同一个文件，检索侧照样能解析（两边各自读，互不影响）
        assert!(crate::run::load_search(Some(&path)).unwrap().is_some());
    }
}
