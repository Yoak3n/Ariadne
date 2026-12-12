//! 知识框架草稿：契约 + 仓储 + `submit_framework_draft` 工具。

mod contract;
mod store;
mod tool;

pub use contract::{
    validate_draft, DraftNode, FrameworkDraft, MAX_DRAFT_DEPTH, MAX_DRAFT_NODES, MAX_LABEL_CHARS,
};
pub use store::FrameworkDraftStore;
pub use tool::SubmitFrameworkDraftTool;
