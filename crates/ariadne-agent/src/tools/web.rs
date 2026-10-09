//! 网络工具：`fetch_url`（单页取正文）+ `crawl`（同域 BFS 取多页）。
//!
//! 只做 HTTP 抓取与正文抽取，不执行 JS（无头浏览器留后续）。
//! 工具错误一律做成 `ToolOutcome::error`。

use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::html;

/// 单页正文上限（字节）。
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// `crawl` 单页正文在报告中的上限（字符）。
const MAX_REPORT_CHARS: usize = 8000;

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

impl WebClient {
    /// 抓一页并抽正文（`fetch_url` 与领域层的 `fetch_source` 共用同一实现）。
    pub async fn fetch_page(&self, url: &str, max_bytes: usize) -> Result<FetchedPage, String> {
        fetch(self, url, max_bytes).await
    }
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

/// 抓取一个 URL 并抽取正文。
async fn fetch(web: &WebClient, url: &str, max_bytes: usize) -> Result<FetchedPage, String> {
    let response = web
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

/// 构造模型可见的工具错误结果。
fn tool_error(tool: &'static str, code: &str, message: impl Into<String>) -> ToolOutcome {
    let message = message.into();
    ToolOutcome::error(
        message,
        ToolError {
            name: tool.into(),
            code: code.into(),
        },
    )
}

/// `fetch_url`：抓取一个页面并返回正文。
pub struct FetchUrlTool {
    web: WebClient,
}

impl FetchUrlTool {
    /// 以共享客户端建工具。
    pub fn new(web: WebClient) -> Self {
        Self { web }
    }
}

impl Tool for FetchUrlTool {
    fn name(&self) -> &'static str {
        "fetch_url"
    }

    fn description(&self) -> &'static str {
        "抓取一个 http(s) URL，返回标题与正文纯文本（HTML 会去标签）"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "要抓取的完整 URL" },
                "max_bytes": { "type": "integer", "description": "响应体上限（字节），缺省 2MiB" }
            },
            "required": ["url"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> BoxFuture<'static, Result<ToolOutcome, ToolError>> {
        let web = self.web.clone();
        let args = run.arguments.clone();
        Box::pin(async move {
            let Some(url) = args.get("url").and_then(|value| value.as_str()) else {
                return Ok(tool_error("fetch_url", "BAD_ARGS", "缺少参数 url"));
            };
            let max_bytes = args
                .get("max_bytes")
                .and_then(|value| value.as_u64())
                .map(|value| value as usize)
                .unwrap_or(MAX_BODY_BYTES);
            match fetch(&web, url, max_bytes).await {
                Ok(fetched) => Ok(ToolOutcome::ok(format!(
                    "# {}\n\n{}",
                    fetched.url, fetched.text
                ))),
                Err(error) => Ok(tool_error("fetch_url", "FETCH", error)),
            }
        })
    }
}

/// `crawl`：从起始 URL 出发，同域广度优先抓取若干页。
pub struct CrawlTool {
    web: WebClient,
}

impl CrawlTool {
    /// 以共享客户端建工具。
    pub fn new(web: WebClient) -> Self {
        Self { web }
    }
}

impl Tool for CrawlTool {
    fn name(&self) -> &'static str {
        "crawl"
    }

    fn description(&self) -> &'static str {
        "从起始 URL 同域广度优先抓取多页，返回各页 URL 与正文（受 max_pages/max_depth 限制）"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "起始 URL" },
                "max_pages": { "type": "integer", "description": "最多抓取页数，缺省 8（上限 32）" },
                "max_depth": { "type": "integer", "description": "最大链接深度，缺省 1（上限 3）" }
            },
            "required": ["url"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> BoxFuture<'static, Result<ToolOutcome, ToolError>> {
        let web = self.web.clone();
        let args = run.arguments.clone();
        Box::pin(async move {
            let Some(start) = args.get("url").and_then(|value| value.as_str()) else {
                return Ok(tool_error("crawl", "BAD_ARGS", "缺少参数 url"));
            };
            let max_pages = args
                .get("max_pages")
                .and_then(|value| value.as_u64())
                .unwrap_or(8)
                .clamp(1, 32) as usize;
            let max_depth = args
                .get("max_depth")
                .and_then(|value| value.as_u64())
                .unwrap_or(1)
                .min(3) as usize;
            let host = match url::Url::parse(start)
                .ok()
                .and_then(|parsed| parsed.host_str().map(str::to_string))
            {
                Some(host) => host,
                None => {
                    return Ok(tool_error(
                        "crawl",
                        "BAD_URL",
                        format!("无法解析 URL：{start}"),
                    ));
                }
            };

            let mut queue: VecDeque<(String, usize)> = VecDeque::new();
            let mut visited: HashSet<String> = HashSet::new();
            let mut report: Vec<String> = Vec::new();
            queue.push_back((start.to_string(), 0));
            visited.insert(start.to_string());

            while let Some((url, depth)) = queue.pop_front() {
                if report.len() >= max_pages {
                    break;
                }
                let fetched = match fetch(&web, &url, MAX_BODY_BYTES).await {
                    Ok(fetched) => fetched,
                    Err(error) => {
                        report.push(format!("## {url}\n\n（抓取失败：{error}）"));
                        continue;
                    }
                };
                let mut text = fetched.text.clone();
                if text.chars().count() > MAX_REPORT_CHARS {
                    text = text.chars().take(MAX_REPORT_CHARS).collect::<String>();
                    text.push_str("\n…（正文超长，已截断）");
                }
                report.push(format!("## {}\n\n{text}", fetched.url));
                if depth < max_depth && fetched.is_html {
                    for link in html::extract_links(&fetched.body, &fetched.url) {
                        if link == start || visited.contains(&link) {
                            continue;
                        }
                        if url::Url::parse(&link)
                            .ok()
                            .and_then(|parsed| parsed.host_str().map(str::to_string))
                            != Some(host.clone())
                        {
                            continue;
                        }
                        visited.insert(link.clone());
                        queue.push_back((link, depth + 1));
                    }
                }
            }

            if report.is_empty() {
                return Ok(tool_error("crawl", "NO_PAGES", "没有抓到任何页面"));
            }
            Ok(ToolOutcome::ok(report.join("\n\n---\n\n")))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_tool_exposes_schema() {
        let tool = FetchUrlTool::new(WebClient::new());
        assert_eq!(tool.name(), "fetch_url");
        assert!(tool.parameters()["properties"]["url"].is_object());
    }

    #[test]
    fn crawl_tool_exposes_schema() {
        let tool = CrawlTool::new(WebClient::new());
        assert_eq!(tool.name(), "crawl");
        assert!(tool.parameters()["properties"]["max_pages"].is_object());
    }

    /// 反爬页识别：命中就抛错，不当正文。
    #[test]
    fn challenge_pages_are_recognized() {
        assert!(challenge_marker("<html><title>Just a moment...</title></html>").is_some());
        assert!(challenge_marker("<html>百度安全验证</html>").is_some());
        assert!(challenge_marker("Checking your browser before accessing").is_some());
        assert!(challenge_marker("这段是正常正文：Python 的列表推导式，讲清楚了就好").is_none());
    }
}
