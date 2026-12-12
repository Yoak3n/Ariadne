//! 构建阶段的**结构化图谱契约** + 工具层结构校验器。
//!
//! 契约由能力层的 `submit_graph` 分批提交（`ariadne_agent::domain::graph`），
//! 这里把提交形状转成 [`GraphSpec`]（见 [`convert`]）后执行结构硬标准。
//! `parse_graph` 仍保留给 CLI 的 `import_graph`（外部 JSON 文件）；Build 不再要求
//! 模型在正文里写 ```json 围栏块。
//!
//! 职责划分：[`types`] 数据形状与词表 · [`convert`] 提交形状 → 契约 ·
//! [`parse`] 从自由文本抠块（CLI） · [`validate`] 结构硬标准 ·
//! [`evidence_gate`] 证据硬门槛（声称锚定必须带已抓取来源）。

mod convert;
mod evidence_gate;
mod order;
mod parse;
mod types;
mod validate;

#[cfg(test)]
mod tests;

pub use evidence_gate::evidence_gate;
pub use order::preorder_labels;
pub use parse::parse_graph;
pub use types::{
    EdgeSpec, GraphSpec, NodeSpec, PathEntrySpec, SourceRef, SourceSpec, TermSpec, EDGE_KINDS,
    EVIDENCE_GRADES, MAX_DEPTH, MAX_EDGE_NOTE, PATH_ENTRY_KINDS, SOURCE_GRADES,
};
pub use validate::{validate, validate_with, GraphLimits};
