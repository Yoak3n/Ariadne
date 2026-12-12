//! Ariadne 领域工具面：把「Ariadne 的业务语义」做成 agent 可调的工具。
//!
//! 分层（与 cos 的分工一致）：本模块只做**校验与收集**——门槛在工具层，
//! 落库由编排层在一轮结束后统一 flush（工具里不摸数据库）。
//! 通用能力（读写文件 / 抓网页）在 [`crate::tools`]，领域能力在这里。
//!
//! 一个工具一个文件：
//! - [`card`]：`write_card` 落卡（总体设计 5.4 / 5.8）；
//! - [`pending`]：`mark_pending` 记待补 / 岔路；
//! - [`term`]：`mark_term` 术语表随聊更新（设计 5.7）；
//! - [`view_tree`]：`view_tree` 看学习状态下钻；
//! - [`verdict`]：`submit_verdict` 费曼检查判定（线③）；
//! - [`evidence`]：`fetch_source` 抓取台账（线① 的「来源可核验」事实源）；
//! - [`plan`]：`submit_plan` / `close_step` 研究计划与步骤状态（P2 计划即状态）；
//! - [`chapter`]：`submit_chapter_spec` 分章规格（P3 提纲活文档的写作接口）；
//! - [`graph`]：`submit_graph` / `finish_graph` 图谱分批提交（线① Build）；
//! - [`course_revision`]：`submit_course_revision` 课程修订改动清单（线① 独立步骤）。
//!
//! 仓储类型（[`CardStore`] / [`PendingStore`] / [`TermStore`] / [`VerdictStore`] /
//! [`EvidenceStore`]）与工具同源：工具写、编排层读，两边共用同一份定义，避免形状漂移。
//!
//! **仓储两族，按消费者选，不要混**：
//! - `take_*`（**取走**）：同一份数据会被**反复消费**时用——plan 的逐步收尾、verdict 的一轮一次。
//!   取走即消费，重复取为空（防重复落库 / 重复上报）。
//! - `list()` / `rejections()`（**只读快照**）：同一轮里**既要落库又要汇报**时用——card / evidence
//!   在同一个函数里先落库、再报数。可重复读；重复落库的幂等由落库侧兜底
//!   （card 的活跃唯一索引 + `ON CONFLICT DO NOTHING`，term 的 upsert）。

pub mod ask;
pub mod brief;
pub mod card;
pub mod chapter;
pub mod course_revision;
pub mod course_title;
pub mod evidence;
pub mod framework_draft;
pub mod graph;
pub mod pending;
pub mod plan;
pub mod term;
pub mod verdict;
pub mod view;
pub mod view_tree;
pub mod vocab;

#[cfg(test)]
mod tests;

pub use ask::{
    validate_answer, validate_form, validate_question, AskAnswer, AskForm, AskItemAnswer,
    AskQuestion, AskQuestionKind, AskSink, AskUserTool, DEFAULT_ASK_TIMEOUT, MAX_ANSWER_TEXT_CHARS,
    MAX_ASK_OPTIONS, MAX_ASK_QUESTIONS, MAX_OPTION_CHARS, MAX_QUESTION_CHARS,
};
pub use brief::{
    validate_brief, BriefStore, LearningBrief, SubmitLearningBriefTool, MAX_GOAL_CHARS, MAX_ITEMS,
    MAX_ITEM_CHARS,
};
pub use card::{CardRecord, CardStore, RejectedCard, WriteCardTool};
pub use chapter::{
    validate_submission as validate_chapter_submission, ChapterSpec, ChapterSpecStore,
    ChapterSpecSubmission, SubmitChapterSpecTool, MAX_SPECS_PER_CALL, ROLES, STATUSES,
};
pub use course_revision::{
    CourseRevisionStore, CourseRevisionSubmission, MoveNode, NewEdge, NewNode, RenameNode,
    RetireNode, SpecRevision, SubmitCourseRevisionTool,
};
pub use course_title::{
    validate_course_title, CourseTitleStore, SubmitCourseTitleTool, MAX_COURSE_TITLE_CHARS,
    MIN_COURSE_TITLE_CHARS,
};
pub use evidence::{
    content_hash, content_hash_bytes, html_title, normalize_url, snippet, spill_file_name,
    EvidenceStore, FetchRecord, FetchSourceTool, SNIPPET_CHARS,
};
pub use framework_draft::{
    validate_draft, DraftNode, FrameworkDraft, FrameworkDraftStore, SubmitFrameworkDraftTool,
    MAX_DRAFT_DEPTH, MAX_DRAFT_NODES, MAX_LABEL_CHARS,
};
pub use graph::{
    EdgeSubmission, FinishGraphTool, GraphStore, GraphSubmission, NodeSubmission,
    PathEntrySubmission, SourceRefSubmission, SourceSubmission, SubmitGraphTool, TermSubmission,
    MAX_NODES_PER_CALL,
};
pub use pending::{MarkPendingTool, PendingItem, PendingStore, PENDING_KINDS};
pub use plan::{
    validate_close, validate_plan, CloseStepTool, PlanStep, PlanStore, PlanSubmission, StepClose,
    SubmitPlanTool, CLOSE_STATUSES, MAX_PLAN_STEPS, MIN_PLAN_STEPS, STEP_STATUSES, TARGET_GRADES,
};
pub use term::{MarkTermTool, TermNote, TermStore};
pub use verdict::{
    validate, MissingItem, SubmitVerdictTool, Verdict, VerdictStore, WrongItem, VERDICTS,
};
pub use view::{DomainView, NodeView, SourceView};
pub use view_tree::ViewTreeTool;
pub use vocab::{FAMILIARITIES, MAX_DEFINITION, MAX_TERM};
