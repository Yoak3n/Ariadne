//! `fetch_source`：真抓一个页面并**登记到来源台账**。
//!
//! 与通用工具 `fetch_url` 的差别只有一条：**它记账**。抓成功的页写进
//! [`EvidenceStore`]，落库时这批记录才能给 `source` 盖上 `content_hash` / `snippet`
//! （`fetched_at` 由编排层落库时盖章）。命中反爬 / 验证页按抓取失败处理——
//! 宁可报错，也不把空壳页当来源（最便宜的一类反幻觉措施）。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use crate::tools::web::{challenge_marker, WebClient};

use super::contract::{content_hash, html_title, snippet, FetchRecord};
use super::store::EvidenceStore;

/// 单页正文上限（字节）——与 `fetch_url` 同一缺省。
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// `fetch_source` 工具。
pub struct FetchSourceTool {
    web: WebClient,
    store: Arc<EvidenceStore>,
}

impl FetchSourceTool {
    /// 以共享 HTTP 客户端 + 本轮台账建工具。
    pub fn new(web: WebClient, store: Arc<EvidenceStore>) -> Self {
        Self { web, store }
    }
}

/// 构造模型可见的工具错误结果。
fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "fetch_source".into(),
            code: code.into(),
        },
    )
}

impl Tool for FetchSourceTool {
    fn name(&self) -> &'static str {
        "fetch_source"
    }

    fn description(&self) -> &'static str {
        "抓取一个 http(s) 页面并登记到来源台账，返回正文与 content_hash。\
         凡是准备写进 sources[] 的 URL，都必须先用它真抓一次——只有抓过的来源，\
         落库时才会带上可核验的内容指纹。抓取失败、或命中反爬/验证页会报错\
         （不会把验证页当正文）。"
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
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let web = self.web.clone();
        let store = self.store.clone();
        let arguments = run.arguments.clone();
        Box::pin(async move {
            let Some(url) = arguments.get("url").and_then(|value| value.as_str()) else {
                return Ok(tool_error("BAD_ARGS", "缺少参数 url"));
            };
            let max_bytes = arguments
                .get("max_bytes")
                .and_then(|value| value.as_u64())
                .map(|value| value as usize)
                .unwrap_or(MAX_BODY_BYTES);

            let fetched = match web.fetch_page(url, max_bytes).await {
                Ok(fetched) => fetched,
                Err(error) => {
                    store.record_rejection("FETCH", &format!("{url} — {error}"));
                    return Ok(tool_error("FETCH", format!("抓取失败：{error}")));
                }
            };

            if let Some(marker) =
                challenge_marker(&fetched.body).or_else(|| challenge_marker(&fetched.text))
            {
                store.record_rejection("CHALLENGE", &format!("{url} — 命中 {marker}"));
                return Ok(tool_error(
                    "CHALLENGE",
                    format!(
                        "该页命中反爬/验证页标记「{marker}」，不作为来源；换一条来源或稍后重试"
                    ),
                ));
            }

            let record = FetchRecord {
                requested: fetched.requested.clone(),
                url: fetched.url.clone(),
                title: html_title(&fetched.body),
                content_hash: content_hash(&fetched.text),
                snippet: snippet(&fetched.text),
                chars: fetched.text.chars().count(),
                truncated: fetched.truncated,
            };
            let hash = record.content_hash.clone();
            let title = record.title.clone();
            store.record(record);

            Ok(ToolOutcome::ok(format!(
                "# {}\ntitle: {}\ncontent_hash: {}\n\n{}",
                fetched.url,
                if title.is_empty() {
                    "（无标题）"
                } else {
                    &title
                },
                hash,
                fetched.text
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_exposes_schema() {
        let tool = FetchSourceTool::new(WebClient::new(), Arc::new(EvidenceStore::new()));
        assert_eq!(tool.name(), "fetch_source");
        assert!(tool.parameters()["properties"]["url"].is_object());
        assert!(tool.description().contains("来源台账"));
    }
}
