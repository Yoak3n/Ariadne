//! 学习需求澄清：契约 + 仓储 + `submit_learning_brief` 工具。

mod contract;
mod store;
mod tool;

pub use contract::{validate_brief, LearningBrief, MAX_GOAL_CHARS, MAX_ITEMS, MAX_ITEM_CHARS};
pub use store::BriefStore;
pub use tool::SubmitLearningBriefTool;
