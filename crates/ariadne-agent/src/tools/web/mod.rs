//! 联网能力：抓取（`fetch_url` / `crawl`）+ HTML 正文抽取 + 检索（`web_search`）。
//!
//! 拆分：共用件与单页抓取（含反爬页识别）在 `client`（私有），两个抓取工具各自一文件
//! （`fetch` / `crawl`），纯文本处理在 [`html`]，检索在 [`search`]。
//!
//! **没有配置就没有 `web_search`**：后端设置来自 `ariadne.local.toml` 的 `[search]`，
//! 由领域层解析后注入（`SearchConfig` 为 `None` 时不挂该工具，而不是挂一个永远报错的工具）。

pub mod html;
pub mod search;

mod client;
mod crawl;
mod fetch;

pub use client::{challenge_marker, FetchedPage, WebClient};
pub use crawl::CrawlTool;
pub use fetch::FetchUrlTool;
