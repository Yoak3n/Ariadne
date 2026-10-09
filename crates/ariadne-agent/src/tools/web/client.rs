//! 抓取基础设施：共享 HTTP 客户端、单页抓取、反爬页识别。
//!
//! `fetch_url` / `crawl` 与领域层的 `fetch_source` 都走同一个 [`WebClient::fetch_page`]，
//! 保证连接池、UA、超时与截断规则只有一份。只做 HTTP 抓取与正文抽取，不执行 JS
//! （无头浏览器留后续）。工具错误一律做成 `ToolOutcome::error`（模型可见），不 panic。

use std::time::Duration;

use cos::session::ToolError;
use cos::tools::ToolOutcome;

use super::html;

/// 单页正文上限（字节）。
pub(super) const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// 共享 HTTP 客户端（连接池 + UA + 超时）。
#[derive(Clone)]
pub struct WebClient {
    client: reqwest::Client,
}

impl WebClient {
    /// 默认客户端。
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("ariadne-agent/0.1 (+https://github.com/Yoak3n/Ariadne)")
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    /// 复用外部客户端（测试注入 mock/自定义传输用）。
    pub fn from_client(client: reqwest::Client) -> Self {
        Self { client }
    }

    /// 底层客户端只读引用：检索后端要发自己的请求（GET/POST + 各家参数）。
    ///
    /// 抓正文仍走 [`WebClient::fetch_page`]，别用它绕开正文抽取与截断。
    pub fn raw(&self) -> &reqwest::Client {
        &self.client
    }

    /// 抓一页并抽正文（`fetch_url` / `crawl` / 领域层 `fetch_source` 共用同一实现）。
    pub async fn fetch_page(&self, url: &str, max_bytes: usize) -> Result<FetchedPage, String> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| format!("请求失败：{error}"))?;
        let status = response.status();
        let final_url = response.url().to_string();
        if !status.is_success() {
            return Err(format!("HTTP {status}：{final_url}"));
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("读取响应失败：{error}"))?;
        let truncated = bytes.len() > max_bytes;
        let slice = if truncated {
            &bytes[..max_bytes]
        } else {
            &bytes[..]
        };
        let body = String::from_utf8_lossy(slice).to_string();
        let is_html = content_type.contains("html") || body.trim_start().starts_with('<');
        let text = if is_html {
            html::to_text(&body)
        } else {
            body.clone()
        };
        let text = if truncated {
            format!("{text}\n\n…（响应超过 {max_bytes} 字节，已截断）")
        } else {
            text
        };
        Ok(FetchedPage {
            url: final_url,
            requested: url.to_string(),
            body,
            is_html,
            text,
            truncated,
        })
    }
}

impl Default for WebClient {
    fn default() -> Self {
        Self::new()
    }
}

/// 一次抓取的结果（`fetch_url` 与领域层的 `fetch_source` 共用）。
pub struct FetchedPage {
    /// 最终 URL（跟随重定向后）。
    pub url: String,
    /// 请求的 URL（重定向前；台账要能按请求 URL 反查）。
    pub requested: String,
    /// 原始响应体（可能截断）。
    pub body: String,
    /// 是否 HTML。
    pub is_html: bool,
    /// 抽取后的正文。
    pub text: String,
    /// 响应体是否被截断。
    pub truncated: bool,
}

/// 反爬 / 验证页的识别标记（命中即视为**抓取失败**，不能当正文用）。
///
/// 宁可报错也不要把「请完成安全验证」「Just a moment…」这种空壳页喂给模型：
/// 那是**最便宜的一类反幻觉措施**（调研结论，见 docs/research/07）。
const CHALLENGE_MARKERS: [&str; 10] = [
    "cf-browser-verification",
    "cf-challenge",
    "just a moment",
    "attention required",
    "enable javascript and cookies",
    "checking your browser",
    "安全验证",
    "验证码",
    "访问过于频繁",
    "captcha",
];

/// 命中的反爬标记（`None` = 看起来是正常页面）。大小写不敏感。
pub fn challenge_marker(text: &str) -> Option<&'static str> {
    let lowered = text.to_lowercase();
    let head: String = lowered.chars().take(4000).collect();
    CHALLENGE_MARKERS
        .iter()
        .find(|marker| head.contains(*marker))
        .copied()
}

/// 构造模型可见的工具错误结果（`fetch_url` / `crawl` 共用）。
pub(super) fn tool_error(
    tool: &'static str,
    code: &str,
    message: impl Into<String>,
) -> ToolOutcome {
    let message = message.into();
    ToolOutcome::error(
        message,
        ToolError {
            name: tool.into(),
            code: code.into(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 反爬页识别：命中就抛错，不当正文。
    #[test]
    fn challenge_pages_are_recognized() {
        assert!(challenge_marker("<html><title>Just a moment...</title></html>").is_some());
        assert!(challenge_marker("<html>百度安全验证</html>").is_some());
        assert!(challenge_marker("Checking your browser before accessing").is_some());
        assert!(challenge_marker("这段是正常正文：Python 的列表推导式，讲清楚了就好").is_none());
    }
}
