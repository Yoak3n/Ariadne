//! `fetch_url`：抓取单页并返回正文。

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::client::{links_section, tool_error, WebClient, MAX_BODY_BYTES};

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
        "抓取一个 http(s) URL，返回标题、正文纯文本（HTML 会去标签）与本页链接清单\
         （翻页/章节入口从中取）"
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
            match web.fetch_page(url, max_bytes).await {
                Ok(fetched) => Ok(ToolOutcome::ok(format!(
                    "# {}\n\n{}{}",
                    fetched.url,
                    fetched.text,
                    links_section(&fetched.links)
                ))),
                Err(error) => Ok(tool_error("fetch_url", "FETCH", error)),
            }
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
}
