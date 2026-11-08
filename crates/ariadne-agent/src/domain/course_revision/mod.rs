//! 课程修订（线① 的独立步骤）：按用户要求改大纲，不重新生成整张图。
//!
//! - [`contract`]：改动清单的形状与工具层门槛；
//! - [`store`]：一轮只收一份；
//! - [`tool`]：`submit_course_revision`。
//!
//! 干跑 / 落库 / 整图校验在 pipeline 的 `research/revise/`。

mod contract;
mod store;
mod tool;
mod validate;

pub use contract::{
    CourseRevisionSubmission, MoveNode, NewEdge, NewNode, RenameNode, RetireNode, SpecRevision,
    EDGE_KINDS, MAX_ADDED_EDGES, MAX_ADDED_NODES, MAX_MOVED_NODES, MAX_RENAMED_NODES,
    MAX_RETIRED_NODES, MAX_SPECS, PLACEMENTS,
};
pub use store::CourseRevisionStore;
pub use tool::SubmitCourseRevisionTool;
