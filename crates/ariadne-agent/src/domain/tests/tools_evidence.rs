//! `fetch_source`：真抓 + 记账的离线路径（本地 HTTP 服务，不碰外网）。
//!
//! 这条路径此前只有一个 schema 测试——**真抓成功 / 反爬页 / HTTP 失败三种走向
//! 都没被离线钉住**。这里用 `TcpListener`（端口交给内核）起本地服务把三种走向钉死：
//! 抓成功要进台账，反爬页与 HTTP 失败都要留痕且**不进**台账。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use super::super::*;
use super::fixtures::*;
use crate::tools::web::WebClient;
use cos::core::Context;
use cos::tools::Tool;

/// 起一个只服务本地连接的 HTTP 服务，回一段固定响应；返回 base URL。
///
/// 端口交给内核（`:0`），并行测试互不打架。
fn serve(response: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑本地端口");
    let port = listener.local_addr().expect("取端口").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            read_request(&mut stream);
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
    });
    format!("http://127.0.0.1:{port}")
}

/// 读到请求头结束（或读不动为止）：请求没读完就回写，客户端会判成 RST。
fn read_request(stream: &mut TcpStream) {
    let mut buf = [0u8; 1024];
    let mut seen: Vec<u8> = Vec::new();
    while seen.len() < 8192 {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                seen.extend_from_slice(&buf[..n]);
                if seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    return;
                }
            }
        }
    }
}

/// 200 + HTML 响应（`Connection: close`：一次连接一条响应）。
fn html_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn fetched_page_is_recorded_in_the_ledger() {
    let base = serve(html_response(
        "<html><head><title>示例页</title></head>\
         <body><p>正文第一段 &amp; 第二句</p></body></html>",
    ));
    let url = format!("{base}/docs/page");
    let store = Arc::new(EvidenceStore::new());
    let tool = FetchSourceTool::new(WebClient::new(), store.clone(), None);

    let outcome = tool
        .execute(
            &Context::root(),
            &run_with("fetch_source", serde_json::json!({ "url": url })),
        )
        .await
        .unwrap();

    assert!(!outcome.is_error, "{}", outcome.content);
    assert!(
        outcome.content.contains("content_hash"),
        "{}",
        outcome.content
    );

    let records = store.list();
    assert_eq!(records.len(), 1, "真抓过就要进台账");
    let record = &records[0];
    assert_eq!(record.title, "示例页");
    assert_eq!(record.requested, url);
    assert!(record.chars > 0);
    assert_eq!(record.content_hash.len(), 16, "FNV-1a 64 位十六进制");
    assert!(
        record.snippet.contains("正文第一段 & 第二句"),
        "实体解码后的正文才进片段：{}",
        record.snippet
    );
    assert!(!record.truncated);

    // 台账按 URL 可反查（请求 URL 与最终 URL 任一命中；尾斜杠归一化后也算同一页）
    assert!(store.find_by_url(&url).is_some());
    assert!(store.find_by_url(&format!("{url}/")).is_some());
}

#[tokio::test]
async fn challenge_pages_are_rejected_and_recorded() {
    let base = serve(html_response(
        "<html><head><title>Just a moment...</title></head>\
         <body>Checking your browser before accessing</body></html>",
    ));
    let store = Arc::new(EvidenceStore::new());
    let tool = FetchSourceTool::new(WebClient::new(), store.clone(), None);

    let outcome = tool
        .execute(
            &Context::root(),
            &run_with("fetch_source", serde_json::json!({ "url": base })),
        )
        .await
        .unwrap();

    assert!(outcome.is_error);
    assert_eq!(outcome.error.unwrap().code, "CHALLENGE");
    assert!(store.is_empty(), "空壳页绝不能进台账");
    let rejections = store.rejections();
    assert_eq!(rejections.len(), 1);
    assert!(rejections[0].starts_with("CHALLENGE"), "{}", rejections[0]);
}

#[tokio::test]
async fn http_errors_are_rejected_and_recorded() {
    let body = "not found";
    let base = serve(format!(
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    let store = Arc::new(EvidenceStore::new());
    let tool = FetchSourceTool::new(WebClient::new(), store.clone(), None);

    let outcome = tool
        .execute(
            &Context::root(),
            &run_with("fetch_source", serde_json::json!({ "url": base })),
        )
        .await
        .unwrap();

    assert!(outcome.is_error);
    assert_eq!(outcome.error.unwrap().code, "FETCH");
    assert!(store.is_empty());
    let rejections = store.rejections();
    assert_eq!(rejections.len(), 1);
    assert!(rejections[0].starts_with("FETCH"), "{}", rejections[0]);
}
