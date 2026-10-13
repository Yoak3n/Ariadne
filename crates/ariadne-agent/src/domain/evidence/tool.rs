//! `fetch_source`：真抓一个页面并**登记到来源台账**。
//!
//! 与通用工具 `fetch_url` 的差别有两条：**它记账**，且**长正文不进上下文**——
//! 全文落盘到工作区 `sources/`（抓取台账的落盘延伸，与「落盘 + 按需回读」
//! 同一原则），模型只拿标题 + content_hash + 预览，要细读用 `read_file` 回读。
//! 抓成功的页写进 [`EvidenceStore`]，落库时这批记录才能给 `source` 盖上
//! `content_hash` / `snippet`（`fetched_at` 由编排层落库时盖章）。命中反爬 /
//! 验证页按抓取失败处理——宁可报错，也不把空壳页当来源（最便宜的一类反幻觉措施）。

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use crate::tools::web::{challenge_marker, links_section, WebClient};

use super::contract::{content_hash, html_title, snippet, FetchRecord};
use super::store::EvidenceStore;

/// 单页正文上限（字节）——与 `fetch_url` 同一缺省。
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// 正文超过该字符数即落盘、上下文只回预览。
const SPILL_THRESHOLD_CHARS: usize = 2000;
/// 预览长度（落盘时）。
const PREVIEW_CHARS: usize = 1200;

/// `fetch_source` 工具。
pub struct FetchSourceTool {
    web: WebClient,
    store: Arc<EvidenceStore>,
    /// 工作区 `sources/` 目录（`None` = 不落盘，正文全量返回——旧调用方/测试用）。
    notes_dir: Option<PathBuf>,
}

impl FetchSourceTool {
    /// 以共享 HTTP 客户端 + 本轮台账建工具；`notes_dir` 给了就启用落盘压缩。
    pub fn new(web: WebClient, store: Arc<EvidenceStore>, notes_dir: Option<PathBuf>) -> Self {
        Self {
            web,
            store,
            notes_dir,
        }
    }
}

/// 落盘或预览：超阈值且给了解析路径时全文落盘、返回预览 + 落盘说明；
/// 否则原样返回全文。
fn spill_or_preview(notes_dir: Option<&Path>, url: &str, text: &str) -> (String, Option<PathBuf>) {
    let chars = text.chars().count();
    let Some(dir) = notes_dir.filter(|_| chars > SPILL_THRESHOLD_CHARS) else {
        return (text.to_string(), None);
    };
    let hash = content_hash(text);
    let file_name = format!("{}.md", &hash[..hash.len().min(12)]);
    let path = dir.join(file_name);
    // 带来源头落盘：模型回读时不用猜这是哪页
    let full = format!("# {url}\n\n{text}");
    // 落盘失败不致命：退回全量返回（上下文变贵但功能不损）
    if std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&path, full))
        .is_err()
    {
        return (text.to_string(), None);
    }
    let preview: String = text.chars().take(PREVIEW_CHARS).collect();
    let body = format!(
        "{preview}\n\n…（全文 {} 字符已落盘：{}；需要细读时用 read_file 回读该路径）",
        chars,
        path.display()
    );
    (body, Some(path))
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
        "抓取一个 http(s) 页面并登记到来源台账，返回标题、content_hash、正文预览与\
         本页链接清单（长正文全文落盘到工作区 sources/，细读用 read_file 回读该路径）。\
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
        let notes_dir = self.notes_dir.clone();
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

            let (text_for_model, _spilled) =
                spill_or_preview(notes_dir.as_deref(), &fetched.url, &fetched.text);
            Ok(ToolOutcome::ok(format!(
                "# {}\ntitle: {}\ncontent_hash: {}\n\n{}{}",
                fetched.url,
                if title.is_empty() {
                    "（无标题）"
                } else {
                    &title
                },
                hash,
                text_for_model,
                links_section(&fetched.links)
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_exposes_schema() {
        let tool = FetchSourceTool::new(WebClient::new(), Arc::new(EvidenceStore::new()), None);
        assert_eq!(tool.name(), "fetch_source");
        assert!(tool.parameters()["properties"]["url"].is_object());
        assert!(tool.description().contains("来源台账"));
    }

    #[test]
    fn short_text_returns_in_full_without_spill() {
        let dir = std::env::temp_dir().join(format!("ariadne-spill-{}", std::process::id()));
        let (body, spilled) = spill_or_preview(Some(&dir), "https://s.test/a", "短正文");
        assert_eq!(body, "短正文", "低于阈值原样返回");
        assert!(spilled.is_none());
    }

    #[test]
    fn long_text_spills_to_disk_and_returns_preview() {
        let dir = std::env::temp_dir().join(format!("ariadne-spill-long-{}", std::process::id()));
        let text = "正文字符。".repeat(1000); // 5000 字符 > 阈值
        let (body, spilled) = spill_or_preview(Some(&dir), "https://s.test/long", &text);
        let path = spilled.expect("超阈值应落盘");
        assert!(path.is_file(), "落盘文件应在场");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.starts_with("# https://s.test/long"), "文件带来源头");
        assert!(written.contains(&text), "全文在盘上");
        assert!(
            body.chars().count() <= PREVIEW_CHARS + 200,
            "上下文只见预览"
        );
        assert!(body.contains("read_file"), "预览带回读指引");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn spill_failure_falls_back_to_full_text() {
        // 目录路径是一个已存在文件的子路径 → create_dir_all 必败
        let blocker =
            std::env::temp_dir().join(format!("ariadne-spill-fail-{}", std::process::id()));
        std::fs::write(&blocker, b"not a dir").unwrap();
        let text = "长正文。".repeat(2000);
        let (body, spilled) = spill_or_preview(Some(&blocker), "https://s.test/x", &text);
        assert!(spilled.is_none(), "落盘失败退回全量");
        assert_eq!(body, text);
        let _ = std::fs::remove_file(&blocker);
    }
}
