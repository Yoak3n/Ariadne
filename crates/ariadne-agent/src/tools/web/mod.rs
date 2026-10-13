//! 联网能力：抓取（`fetch_url` / `crawl`）+ HTML 正文抽取 + 检索（`web_search`）
//! + 无头浏览器渲染（`render`，配了 `[browser]` 才启用）。
//!
//! 拆分：共用件与单页抓取（含反爬页识别、可选浏览器渲染）在 `client`（私有），
//! 两个抓取工具各自一文件（`fetch` / `crawl`），纯文本处理在 [`html`]，
//! 检索在 [`search`]，浏览器渲染在 [`render`]。
//!
//! **没有配置就没有该能力**：`web_search` 看后端表、渲染看 `[browser]` 表——
//! 都是不挂/不启用，而不是挂一个永远报错的工具。

pub mod html;
pub mod render;
pub mod search;

mod client;
mod crawl;
mod fetch;

pub use client::{challenge_marker, links_section, FetchedPage, WebClient};
pub use crawl::CrawlTool;
pub use fetch::FetchUrlTool;
pub use render::{RenderConfig, Renderer};
