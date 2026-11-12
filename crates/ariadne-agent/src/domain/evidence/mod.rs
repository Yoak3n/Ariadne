//! `fetch_source` 抓取台账：contract（归一化 / 指纹 / 片段）+ store + tool。
//!
//! 与 [`crate::domain::verdict`] 同形：**门槛与记账在工具层，落库由编排层 flush**。
//! 它给线① 的「来源可核验」提供唯一的事实来源：
//! 落库时 `source.fetched_at / content_hash / snippet` 三列只从这份台账来。

mod contract;
mod store;
mod tool;

pub use contract::{
    collapse, content_hash, content_hash_bytes, html_title, normalize_url, snippet,
    spill_file_name, FetchRecord, SNIPPET_CHARS,
};
pub use store::EvidenceStore;
pub use tool::FetchSourceTool;
