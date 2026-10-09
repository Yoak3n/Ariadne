//! `web_search`：找来源（**真检索**的第一步）。
//!
//! 后端是**候选式**的：`searxng`（自建、零成本，可开百度/360/搜狗兜中文长尾）
//! 或 `tavily`（托管 API）。设置来自 `ariadne.local.toml` 的 `[search]`，
//! 由领域层解析（`ariadne-pipeline::search`）后注入本工具。
//!
//! **没有配置就没有这个工具**：能力不存在，比挂一个永远报错的工具好——
//! 与「动作可用性收窄」同一条原则（调研结论，见 docs/research/02）。
//!
//! 两个后端的响应解析都是纯函数（[`parse_searxng`] / [`parse_tavily`]），可离线单测。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::web::WebClient;

/// 检索后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchBackend {
    /// 自建 SearXNG（`GET {base}/search?format=json`）。
    Searxng,
    /// Tavily（`POST {base}/search`）。
    Tavily,
}

impl SearchBackend {
    /// 后端 id（配置值与日志用）。
    pub fn id(&self) -> &'static str {
        match self {
            SearchBackend::Searxng => "searxng",
            SearchBackend::Tavily => "tavily",
        }
    }

    /// 从配置字符串解析（大小写不敏感）。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "searxng" => Some(SearchBackend::Searxng),
            "tavily" => Some(SearchBackend::Tavily),
            _ => None,
        }
    }
}

/// 一次检索的设置。
#[derive(Debug, Clone)]
pub struct SearchConfig {
    /// 后端。
    pub backend: SearchBackend,
    /// 后端端点（不含路径；尾部斜杠已在解析时去掉）。
    pub base_url: String,
    /// API key（searxng 不需要）。
    pub api_key: Option<String>,
    /// 缺省返回条数。
    pub max_results: usize,
}

/// 一条检索结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// 标题。
    pub title: String,
    /// URL。
    pub url: String,
    /// 摘要（后端给什么就是什么；可能为空）。
    pub snippet: String,
}

/// 渲染成模型可见的编号清单。
pub fn render_hits(query: &str, hits: &[SearchHit]) -> String {
    if hits.is_empty() {
        return format!(
            "检索「{query}」没有返回结果。换个说法，或直接用 fetch_source 抓已知 URL。"
        );
    }
    let mut out = format!("检索「{query}」共 {} 条：\n", hits.len());
    for (index, hit) in hits.iter().enumerate() {
        let snippet = if hit.snippet.is_empty() {
            String::new()
        } else {
            format!("\n   {}", hit.snippet)
        };
        out.push_str(&format!(
            "{}. {}\n   {}{}\n",
            index + 1,
            hit.title,
            hit.url,
            snippet
        ));
    }
    out.push_str("\n（要作为来源，必须再用 fetch_source 真抓一次。）");
    out
}

/// 解析 SearXNG 的 `format=json` 响应。
pub fn parse_searxng(body: &str, max: usize) -> Result<Vec<SearchHit>, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("SearXNG 响应不是 JSON：{e}"))?;
    let results = value["results"]
        .as_array()
        .ok_or_else(|| "SearXNG 响应缺少 results 数组".to_string())?;
    Ok(results
        .iter()
        .filter_map(|item| {
            let url = item["url"].as_str()?.trim();
            if url.is_empty() {
                return None;
            }
            Some(SearchHit {
                title: item["title"].as_str().unwrap_or("").trim().to_string(),
                url: url.to_string(),
                snippet: item["content"]
                    .as_str()
                    .or_else(|| item["snippet"].as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
            })
        })
        .take(max)
        .collect())
}

/// 解析 Tavily 的 `/search` 响应。
pub fn parse_tavily(body: &str, max: usize) -> Result<Vec<SearchHit>, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("Tavily 响应不是 JSON：{e}"))?;
    let results = value["results"]
        .as_array()
        .ok_or_else(|| "Tavily 响应缺少 results 数组".to_string())?;
    Ok(results
        .iter()
        .filter_map(|item| {
            let url = item["url"].as_str()?.trim();
            if url.is_empty() {
                return None;
            }
            Some(SearchHit {
                title: item["title"].as_str().unwrap_or("").trim().to_string(),
                url: url.to_string(),
                snippet: item["content"].as_str().unwrap_or("").trim().to_string(),
            })
        })
        .take(max)
        .collect())
}

/// `web_search` 工具。
pub struct SearchTool {
    web: WebClient,
    config: Arc<SearchConfig>,
}

impl SearchTool {
    /// 以共享 HTTP 客户端 + 检索设置建工具。
    pub fn new(web: WebClient, config: SearchConfig) -> Self {
        Self {
            web,
            config: Arc::new(config),
        }
    }

    /// 后端 id（装配日志用）。
    pub fn backend_id(&self) -> &'static str {
        self.config.backend.id()
    }

    /// 发一次检索请求，返回解析后的结果。
    async fn run_query(
        &self,
        query: &str,
        max: usize,
        site: Option<&str>,
    ) -> Result<Vec<SearchHit>, String> {
        let config = self.config.clone();
        let query_with_site = match site.map(str::trim).filter(|s| !s.is_empty()) {
            Some(domain) => format!("{query} site:{domain}"),
            None => query.to_string(),
        };
        match config.backend {
            SearchBackend::Searxng => {
                let url = format!(
                    "{}/search?q={}&format=json",
                    config.base_url,
                    urlencode(&query_with_site)
                );
                let response = self
                    .web
                    .raw()
                    .get(&url)
                    .send()
                    .await
                    .map_err(|e| format!("请求 SearXNG 失败：{e}"))?;
                let status = response.status();
                let body = response
                    .text()
                    .await
                    .map_err(|e| format!("读 SearXNG 响应失败：{e}"))?;
                if !status.is_success() {
                    return Err(format!("SearXNG HTTP {status}：{body}"));
                }
                parse_searxng(&body, max)
            }
            SearchBackend::Tavily => {
                let api_key = config
                    .api_key
                    .clone()
                    .ok_or_else(|| "Tavily 需要 api_key".to_string())?;
                let payload = serde_json::json!({
                    "api_key": api_key,
                    "query": query_with_site,
                    "max_results": max,
                    "search_depth": "basic",
                });
                let response = self
                    .web
                    .raw()
                    .post(format!("{}/search", config.base_url))
                    .json(&payload)
                    .send()
                    .await
                    .map_err(|e| format!("请求 Tavily 失败：{e}"))?;
                let status = response.status();
                let body = response
                    .text()
                    .await
                    .map_err(|e| format!("读 Tavily 响应失败：{e}"))?;
                if !status.is_success() {
                    return Err(format!("Tavily HTTP {status}：{body}"));
                }
                parse_tavily(&body, max)
            }
        }
    }
}

/// 最小百分号编码（query 里的空格与保留字符；不引新依赖）。
fn urlencode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// 构造模型可见的工具错误结果。
fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "web_search".into(),
            code: code.into(),
        },
    )
}

impl Tool for SearchTool {
    fn name(&self) -> &'static str {
        "web_search"
    }

    fn description(&self) -> &'static str {
        "联网检索，返回标题 / URL / 摘要。用它找**目录级**来源（官方文档目录、经典教程目录、\
         课程大纲）与解释性素材；检索结果只是线索——每条要作为来源的 URL 都必须再用 \
         fetch_source 真抓一次。可选 site 参数限定域名。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "检索词（中文语境可直接用中文）" },
                "max_results": { "type": "integer", "description": "返回条数（缺省按配置，上限 20）" },
                "site": { "type": "string", "description": "限定域名，如 docs.python.org（可省）" }
            },
            "required": ["query"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let query = run
            .arguments
            .get("query")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let Some(query) = query else {
            return Box::pin(async { Ok(tool_error("BAD_ARGS", "缺少参数 query")) });
        };
        let max = run
            .arguments
            .get("max_results")
            .and_then(|value| value.as_u64())
            .map(|value| value as usize)
            .unwrap_or(self.config.max_results)
            .clamp(1, 20);
        let site = run
            .arguments
            .get("site")
            .and_then(|value| value.as_str())
            .map(str::to_string);
        let web = self.web.clone();
        let config = self.config.clone();
        Box::pin(async move {
            let tool = SearchTool { web, config };
            match tool.run_query(&query, max, site.as_deref()).await {
                Ok(hits) => Ok(ToolOutcome::ok(render_hits(&query, &hits))),
                Err(error) => Ok(tool_error("SEARCH", error)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(backend: SearchBackend) -> SearchConfig {
        SearchConfig {
            backend,
            base_url: "http://127.0.0.1:8080".into(),
            api_key: None,
            max_results: 8,
        }
    }

    #[test]
    fn backend_parsing_is_case_insensitive() {
        assert_eq!(
            SearchBackend::parse("SearXNG"),
            Some(SearchBackend::Searxng)
        );
        assert_eq!(SearchBackend::parse("tavily"), Some(SearchBackend::Tavily));
        assert_eq!(SearchBackend::parse("bing"), None);
    }

    #[test]
    fn searxng_results_are_parsed_and_capped() {
        let body = r#"{"results":[
            {"title":"Python 教程","url":"https://docs.python.org/3/tutorial/","content":"官方教程目录"},
            {"title":"空 URL","url":"","content":"忽略"},
            {"title":"第二","url":"https://example.com/b","snippet":"来自 snippet 字段"}
        ]}"#;
        let hits = parse_searxng(body, 1).unwrap();
        assert_eq!(hits.len(), 1, "max 生效且空 URL 被丢");
        assert_eq!(hits[0].title, "Python 教程");
        let all = parse_searxng(body, 8).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].snippet, "来自 snippet 字段");
    }

    #[test]
    fn tavily_results_are_parsed() {
        let body = r#"{"results":[{"title":"PEP 8","url":"https://peps.python.org/pep-0008/","content":"风格指南"}]}"#;
        let hits = parse_tavily(body, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://peps.python.org/pep-0008/");
    }

    #[test]
    fn malformed_bodies_are_errors_not_panics() {
        assert!(parse_searxng("<html>not json</html>", 5).is_err());
        assert!(parse_tavily("{}", 5).is_err());
    }

    #[test]
    fn rendering_mentions_the_fetch_requirement() {
        let hits = vec![SearchHit {
            title: "标题".into(),
            url: "https://example.com".into(),
            snippet: String::new(),
        }];
        let text = render_hits("Python", &hits);
        assert!(text.contains("fetch_source"));
        assert!(text.contains("检索「Python」共 1 条"));
        assert!(render_hits("x", &[]).contains("没有返回结果"));
    }

    #[test]
    fn query_encoding_covers_chinese_and_spaces() {
        assert_eq!(urlencode("Python 列表"), "Python%20%E5%88%97%E8%A1%A8");
    }

    #[test]
    fn tool_exposes_schema() {
        let tool = SearchTool::new(WebClient::new(), config(SearchBackend::Searxng));
        assert_eq!(tool.name(), "web_search");
        assert_eq!(tool.backend_id(), "searxng");
        assert!(tool.parameters()["properties"]["query"].is_object());
    }
}
