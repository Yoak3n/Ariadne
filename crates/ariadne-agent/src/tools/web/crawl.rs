//! `crawl`：从起始 URL 出发，同域广度优先抓取多页。

use std::collections::{HashSet, VecDeque};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::client::{tool_error, WebClient, MAX_BODY_BYTES};
use super::html;

/// `crawl` 单页正文在报告中的上限（字符）。
const MAX_REPORT_CHARS: usize = 8000;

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
        "从起始 URL 同域广度优先抓取多页，返回各页 URL 与正文（受 max_pages/max_depth 限制）。\
         用于整站/多页文档的批量取材；结果不进来源台账，其中任何 URL 写进来源前\
         仍须逐条 fetch_source 真抓。"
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
                let fetched = match web.fetch_page(&url, MAX_BODY_BYTES).await {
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
    fn crawl_tool_exposes_schema() {
        let tool = CrawlTool::new(WebClient::new());
        assert_eq!(tool.name(), "crawl");
        assert!(tool.parameters()["properties"]["max_pages"].is_object());
    }
}
