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
//! - [`chapter`]：`submit_chapter_spec` 分章规格（P3 提纲活文档的写作接口）。
//!
//! 仓储类型（[`CardStore`] / [`PendingStore`] / [`TermStore`] / [`VerdictStore`] /
//! [`EvidenceStore`]）与工具同源：工具写、编排层读，两边共用同一份定义，避免形状漂移。

pub mod card;
pub mod chapter;
pub mod evidence;
pub mod pending;
pub mod plan;
pub mod term;
pub mod verdict;
pub mod view;
pub mod view_tree;
pub mod vocab;

#[cfg(test)]
mod tests;

pub use card::{CardRecord, CardStore, RejectedCard, WriteCardTool};
pub use chapter::{
    validate_submission as validate_chapter_submission, ChapterSpec, ChapterSpecStore,
    ChapterSpecSubmission, SubmitChapterSpecTool, MAX_SPECS_PER_CALL, ROLES, STATUSES,
};
pub use evidence::{
    content_hash, normalize_url, EvidenceStore, FetchRecord, FetchSourceTool, SNIPPET_CHARS,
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
