//! 分章规格（P3）：契约 + 门槛 + 工具。
//!
//! 拆三块：`contract`（词表 / 类型 / `validate`，纯逻辑）、
//! `store`（本轮收集，工具写编排层读）、`tool`（`submit_chapter_spec` 本身）。
//!
//! 与图谱「同形 / 有序 / 层级分明」的校验需要库（节点深度、阅读序、依赖边、术语表、
//! 抓取台账），在编排层 flush 关口做（见 `research/spec.rs`）。

mod contract;
mod store;
mod tool;

pub use contract::{
    validate_submission, ChapterSpec, ChapterSpecSubmission, MAX_SPECS_PER_CALL, ROLES, STATUSES,
};
pub use store::ChapterSpecStore;
pub use tool::SubmitChapterSpecTool;
