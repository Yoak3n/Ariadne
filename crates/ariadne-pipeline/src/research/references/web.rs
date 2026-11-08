//! 网页 / 在线资料的抓取：正文、标题、媒体字节。
//!
//! 与 agent 的 `fetch_url` 共用同一个 [`WebClient`]（同一 UA / 超时），
//! 但这里是**用户在起跑前指定的资料**，抓取发生在生成之前，结果直接落工作区。

use ariadne_agent::domain::html_title;
use ariadne_agent::tools::web::WebClient;

/// 抓到的网页资料。
pub(super) struct WebDocument {
    /// 最终 URL（跟随重定向后）。
    pub(super) url: String,
    /// 网页标题（没有就用 URL）。
    pub(super) title: String,
    /// 抽取后的正文。
    pub(super) text: String,
    /// 是否被截断。
    pub(super) truncated: bool,
}

/// 抓一个网页并抽正文。
pub(super) async fn fetch_document(web: &WebClient, url: &str) -> Result<WebDocument, String> {
    let page = web
        .fetch_page(url, 8 * 1024 * 1024)
        .await
        .map_err(|error| format!("网页抓取失败：{error}"))?;
    let title = extract_title(&page.body).unwrap_or_else(|| page.url.clone());
    if page.text.trim().is_empty() {
        return Err("网页没有可读正文（可能是纯 JS 页面或需要登录）".to_string());
    }
    Ok(WebDocument {
        url: page.url,
        title,
        text: page.text,
        truncated: page.truncated,
    })
}

/// 下载二进制（图片 / 视频文件 URL）。
pub(super) async fn download(
    web: &WebClient,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let response = web
        .raw()
        .get(url)
        .send()
        .await
        .map_err(|error| format!("下载失败：{error}"))?;
    if !response.status().is_success() {
        return Err(format!("下载失败：HTTP {}", response.status()));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("读取下载内容失败：{error}"))?;
    if bytes.len() > max_bytes {
        return Err(format!("文件超过上限 {max_bytes} 字节"));
    }
    Ok(bytes.to_vec())
}

/// 从 HTML 里抽标题；非 HTML 返回 None。
fn extract_title(body: &str) -> Option<String> {
    let title = html_title(body);
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}
