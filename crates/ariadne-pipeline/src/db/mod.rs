//! SQLite 学习状态库：`docs/db-schema.sql` 是唯一 schema 来源（[`schema`] 引入）。
//!
//! 分层纪律：事实源 = SessionEvent JSONL；本库 = 投影 + 可查询元数据。
//! 删除 = retire；所有业务行带 domain_id；每跑一次 generate = 一个新 domain 行（历史不覆盖）。
//!
//! 覆盖面：schema 的 12 张业务表全部接通——
//! domain / node / edge / source / node_source / term / term_prereq / term_alias /
//! path_state / path_entry / behavior_signal / card；
//! 另有研究计划两表 research_plan / research_step（P2）与分章规格表 chapter_spec（P3）。
//!
//! 职责划分：[`state`] 库句柄与生命周期 · [`schema`] 建库与补列 · [`types`] 行类型与
//! IPC 形状 · [`util`] id/时间戳 · [`write`] 写侧 · [`read`] 读侧与聚合快照。

mod delete_domain;
mod edit_card;
mod edit_node;
mod edit_term;
mod grade;
mod material;
mod order;
mod read;
mod read_card;
mod read_domain;
mod read_graph;
mod read_plan;
mod read_spec;
mod read_term_mentions;
mod reference;
mod revision_tx;
mod schema;
mod seed;
mod state;
mod syllabus;
mod tree;
mod types;
mod util;
mod write;
mod write_graph;
mod write_path;
mod write_plan;
mod write_spec;
mod write_term;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_card;

#[cfg(test)]
mod tests_edit;

#[cfg(test)]
mod tests_mentions;

#[cfg(test)]
mod tests_migrate;

#[cfg(test)]
mod tests_chapter;

#[cfg(test)]
mod tests_plan;

#[cfg(test)]
mod tests_reference;

#[cfg(test)]
mod tests_seed;

#[cfg(test)]
mod tests_delete_domain;

#[cfg(test)]
pub(crate) mod tests_fixture;

pub use delete_domain::DomainDelete;
pub use edit_node::LIFECYCLES;
pub use edit_term::TermUpsert;
pub use grade::{best_source_grade, grade_from_evidence, SOURCE_PRIORITY, UNKNOWN};
pub use reference::UserSource;
pub use seed::SeedReport;
pub use state::StateDb;
pub use syllabus::{is_lesson_node, lesson_at_or_after, lessons, next_lesson};
pub use tree::{MAX_DEPTH, SECTION_MIN_DEPTH};
pub use types::{
    Bucket, CardFlush, CardRow, ChapterSpecRow, DomainRow, EdgeRow, GraphInsert, MaterialRow,
    NodeRow, Overview, PathEntryRow, PlanInsert, PlanSummary, ResearchPlanRow, ResearchStepRow,
    RetiredCard, RetiredNode, SignalRow, Snapshot, SourceRow, TermMentionRow, TermPrereq, TermRow,
    Trash, FAMILIARITIES, MAX_ALIAS, MAX_DEFINITION, SIGNAL_KINDS,
};
pub use write_spec::ChapterSpecInput;
