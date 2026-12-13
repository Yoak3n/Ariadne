//! SQLite 学习状态库：`docs/db-schema.sql` 是唯一 schema 来源（[`schema`] 引入）。
//!
//! 分层纪律：事实源 = SessionEvent JSONL；本库 = 投影 + 可查询元数据。
//! 删除 = retire；所有业务行带 domain_id；每跑一次 generate = 一个新 domain 行（历史不覆盖）。
//!
//! 覆盖面：schema 的 14 张业务表全部接通——
//! domain / node / edge / source / node_source / term / term_prereq / term_alias /
//! path_state / path_entry / behavior_signal / card / note / quiz_attempt；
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
mod note_types;
mod order;
mod read;
mod read_card;
mod read_domain;
mod read_graph;
mod read_note;
mod read_plan;
mod read_quiz;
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
mod write_note;
mod write_path;
mod write_plan;
mod write_quiz;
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
mod tests_notes;

#[cfg(test)]
mod tests_quiz;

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
mod tests_fixture;

/// 夹具只有 `sample_spec` 跨层（其它测试文件用）；其余件留在 `db` 里。
#[cfg(test)]
pub use tests_fixture::sample_spec;

/// 连接级 API（事务里复用）：给 `research::revise` 等子系统在自持事务中调用。
///
/// 关联函数没法用 `use` 重导出，所以这些动作写成自由函数、在本层一处收口；
/// 定义留在各自的 `write*` / `edit_node` 文件里。
pub use edit_node::{move_sibling_before_on, rename_node_on, reparent_node_on, retire_node_on};
pub use revision_tx::{
    clear_current_node_on, first_section_on, insert_edge_on, insert_node_on, node_depth_on,
    node_summaries, reset_lifecycles_on, resolve_node_on,
};
pub use state::transaction;
pub use write_path::set_current_node_on;
pub use write_spec::upsert_chapter_spec_on;

pub use delete_domain::DomainDelete;
pub use edit_node::LIFECYCLES;
pub use edit_term::TermUpsert;
pub use grade::{best_source_grade, grade_from_evidence, SOURCE_PRIORITY, UNKNOWN};
pub use note_types::{NoteRow, QuizAttemptRow};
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
