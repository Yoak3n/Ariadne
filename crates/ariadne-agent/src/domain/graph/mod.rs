//! 图谱提交（线① Build）：分批收集节点 / 边 / 术语 / 来源 / 路径。
//!
//! - [`contract`]：批形状与批级门槛（数量上限 / 必填 / 词表）；
//! - [`store`]：跨批次合并（节点与来源 id 唯一）、`finish` 标记、`take` 取走；
//! - [`tool`]：`submit_graph` / `finish_graph` 两个工具。
//!
//! 结构校验、教材锚点、证据门槛与落库都在编排层（pipeline 的 `research/build.rs`）。

mod contract;
mod store;
mod tool;

pub use contract::{
    EdgeSubmission, GraphSubmission, NodeSubmission, PathEntrySubmission, SourceRefSubmission,
    SourceSubmission, TermSubmission, EVIDENCE_GRADES, MAX_EDGES_PER_CALL, MAX_NODES_PER_CALL,
    MAX_PATH_ENTRIES_PER_CALL, MAX_SOURCES_PER_CALL, MAX_TERMS_PER_CALL, PATH_ENTRY_KINDS,
    SOURCE_GRADES,
};
pub use store::GraphStore;
pub use tool::{FinishGraphTool, SubmitGraphTool};
