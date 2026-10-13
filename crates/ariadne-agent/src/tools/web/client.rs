//! 抓取基础设施：共享 HTTP 客户端、单页抓取、反爬页识别、可选无头浏览器渲染。
//!
//! `fetch_url` / `crawl` 与领域层的 `fetch_source` 都走同一个 [`WebClient::fetch_page`]，
//! 保证连接池、UA、超时与截断规则只有一份。配了渲染器时先经真实浏览器渲染
//! （JS 页面可读、懒加载触发），渲染失败回退纯 HTTP 并在正文里显式注明——
//! 降级可以，静默降级不行。工具错误一律做成 `ToolOutcome::error`（模型可见），不 panic。

use std::time::Duration;

use cos::session::ToolError;
use cos::tools::ToolOutcome;

use super::html;
use super::render::Renderer;

/// 单页正文上限（字节）。
pub(super) const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// 附进工具结果的链接条数上限（目录页链接可达几百条，全量会吃爆上下文）。
const MAX_PAGE_LINKS: usize = 50;

/// 共享抓取客户端（HTTP 连接池 + UA + 超时 + 可选浏览器渲染）。
#[derive(Clone)]
pub struct WebClient {
    client: reqwest::Client,
    renderer: Option<Renderer>,
}

impl WebClient {
    /// 默认客户端（不启用渲染）。
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("ariadne-agent/0.1 (+https://github.com/Yoak3n/Ariadne)")
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            renderer: None,
        }
    }

    /// 挂无头浏览器渲染器（`None` = 纯 HTTP，现状不变）。
    pub fn with_renderer(mut self, renderer: Option<Renderer>) -> Self {
        self.renderer = renderer;
        self
    }

    /// 复用外部客户端（测试注入 mock/自定义传输用）。
    pub fn from_client(client: reqwest::Client) -> Self {
        Self {
            client,
            renderer: None,
        }
    }

    /// 底层客户端只读引用：检索后端要发自己的请求（GET/POST + 各家参数）。
    ///
    /// 抓正文仍走 [`WebClient::fetch_page`]，别用它绕开正文抽取与截断。
    pub fn raw(&self) -> &reqwest::Client {
        &self.client
    }

    /// 抓一页并抽正文（`fetch_url` / `crawl` / 领域层 `fetch_source` 共用同一实现）。
    ///
    /// 配了渲染器先走真实浏览器；失败回退纯 HTTP 并在正文注明。
    pub async fn fetch_page(&self, url: &str, max_bytes: usize) -> Result<FetchedPage, String> {
        if let Some(renderer) = &self.renderer {
            match renderer.render(url).await {
                Ok(rendered) => {
                    let (body, truncated) = cap_bytes(rendered.html, max_bytes);
                    return Ok(page_from_html(
                        url,
                        rendered.url,
                        body,
                        true,
                        truncated,
                        max_bytes,
                    ));
                }
                Err(error) => {
                    let mut page = self.fetch_http(url, max_bytes).await?;
                    page.text.push_str(&format!(
                        "\n\n（无头浏览器渲染失败：{error}；以上是未经渲染的 HTTP 响应，\
                         JS 页面可能只有空壳）"
                    ));
                    return Ok(page);
                }
            }
        }
        self.fetch_http(url, max_bytes).await
    }

    /// 纯 HTTP 抓一页并抽正文。
    async fn fetch_http(&self, url: &str, max_bytes: usize) -> Result<FetchedPage, String> {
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
        Ok(page_from_html(
            url, final_url, body, is_html, truncated, max_bytes,
        ))
    }
}

impl Default for WebClient {
    fn default() -> Self {
        Self::new()
    }
}

/// 一次抓取的结果（`fetch_url` 与领域层的 `fetch_source` 共用）。
pub struct FetchedPage {
    /// 最终 URL（跟随重定向后；浏览器渲染则是渲染后的最终 URL）。
    pub url: String,
    /// 请求的 URL（重定向前；台账要能按请求 URL 反查）。
    pub requested: String,
    /// 原始响应体（可能截断）。
    pub body: String,
    /// 是否 HTML。
    pub is_html: bool,
    /// 抽取后的正文。
    pub text: String,
    /// 本页可导航链接（HTML 页才有；已剔除静态资源、去重、截到 [`MAX_PAGE_LINKS`] 条）。
    pub links: Vec<String>,
    /// 响应体是否被截断。
    pub truncated: bool,
}

/// HTTP 与浏览器渲染两条路共用的后处理：正文抽取 + 截断注记 + 链接清单。
fn page_from_html(
    requested: &str,
    final_url: String,
    body: String,
    is_html: bool,
    truncated: bool,
    max_bytes: usize,
) -> FetchedPage {
    let text = if is_html {
        html::to_text(&body)
    } else {
        body.clone()
    };
    let text = if truncated {
        format!("{text}\n\n…（内容超过 {max_bytes} 字节，已截断）")
    } else {
        text
    };
    // 链接清单只对 HTML 页有意义；供模型看见翻页/章节入口（crawl 内部也用它选路）
    let links = if is_html {
        html::extract_links(&body, &final_url)
            .into_iter()
            .take(MAX_PAGE_LINKS)
            .collect()
    } else {
        Vec::new()
    };
    FetchedPage {
        url: final_url,
        requested: requested.to_string(),
        body,
        is_html,
        text,
        links,
        truncated,
    }
}

/// 按字节上限截断字符串（不劈开 UTF-8 字符）。
fn cap_bytes(body: String, max_bytes: usize) -> (String, bool) {
    if body.len() <= max_bytes {
        return (body, false);
    }
    let mut end = max_bytes;
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    (body[..end].to_string(), true)
}

/// 把本页链接清单渲染进工具结果；空清单返回空串（输出形状不变）。
///
/// 链接只是「翻页/章节入口」，不进台账——写进来源前仍须逐条真抓，
/// 这条纪律在措辞里随身携带，不依赖提示词自觉。
pub fn links_section(links: &[String]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "\n\n---\n\n## 本页链接（{} 条；写进来源前需逐条真抓）\n",
        links.len()
    );
    for link in links {
        out.push_str(&format!("- {link}\n"));
    }
    out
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

    /// 空清单不渲染（非 HTML 页输出形状不变）；有清单时逐条列出并带真抓纪律。
    #[test]
    fn links_section_renders_only_when_present() {
        assert_eq!(links_section(&[]), "");
        let links = vec!["https://site.test/page-2".to_string()];
        let rendered = links_section(&links);
        assert!(rendered.contains("## 本页链接（1 条"));
        assert!(rendered.contains("- https://site.test/page-2"));
        assert!(rendered.contains("逐条真抓"));
    }
}
