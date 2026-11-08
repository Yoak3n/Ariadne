//! 用户提供的参考资料：按类型摄取、索引、清单与阶段任务消息。
//!
//! 参考资料是**一等来源**：能读的正文落在工作区 `references/`，索引在
//! `references/index.md`，清单在 `references/manifest.json`；续跑按清单恢复。
//! 落库时它们是 `source.imported_by = 'user'` 且带内容指纹——证据门槛把它们
//! 与 `fetch_source` 真抓过的网页同等对待（可标【锚定】）。
//!
//! 目录即材料：
//! - [`extract`]：PDF / DOCX / PPTX / EPUB / HTML / 纯文本 → 正文；
//! - [`web`]：网页正文 / 图片字节；
//! - [`media`]：图片 OCR、在线视频字幕、不可读媒体的说明；
//! - [`prepare`]：按类型准备（文件 / URL / 粘贴文本）；
//! - [`store`]：落地、清单、续跑合并；
//! - [`index`]：agent 先读的索引（预览 + 小标题）；
//! - [`task`]：阶段任务消息里的清单（取材口径 / 构建引用口径）。

mod extract;
mod index;
mod media;
mod naming;
mod prepare;
mod store;
mod task;
mod text;
mod types;
mod web;

#[cfg(test)]
mod tests;

pub(crate) use types::ReferenceEntry;
pub use types::ReferenceInput;

pub(crate) use store::ingest;
pub(crate) use task::{citation_block, study_block};
