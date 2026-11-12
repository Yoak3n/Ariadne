//! 一次运行的**外壳契约**：流程词表 / 事件出口 / 收尾报告 / 外部服务设置。
//!
//! 这三类东西是三条线共用的**外围**，不是领域本体（`research/` `chat/` `check/`
//! `db/` `graph/`）：
//! - 输入：[`LlmSettings`] + [`LlmArgs`] / [`load_search`] / [`load_browser`]；
//! - 输出：[`emit`] + [`PipelineEvent`]（stdout 与订阅投影）/ [`emit_report`]；
//! - 实时出口：[`TeeAdapter`]（正文 / 推理增量）+ [`attach_tool_activity`]（工具往返）
//!   + [`SectionPhase`]（换节进度）；
//! - 词表：[`Stage`]（线① 的阶段，`prompts/` 也要它）。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）。
//!
//! 请求层指数退避不在本模块：机制在 cos-llm 的 `RetryAdapter`（见 `run/llm.rs`
//! 的 `build_resilient_adapter`），这里只留装配。

mod activity;
pub mod approval;
mod browser;
mod events;
mod llm;
mod paths;
mod report;
mod search;
mod slug;
mod stage;
mod stream;

#[cfg(test)]
mod activity_tests;

pub use activity::{attach_tool_activity, Activity, ActivityFace, ActivitySink};
pub use browser::load as load_browser;
pub use events::{brief, emit, subscribe, PipelineEvent, Subscription};
pub use llm::{
    test_connection, FileConfig, LlmArgs, LlmSettings, DEFAULT_BASE_URL, DEFAULT_CONFIG_FILE,
    DEFAULT_MODEL,
};
pub use paths::{
    app_data_dir, course_artifacts, course_sessions_dir, resolve as resolve_course_paths,
    sessions_dir, CoursePaths,
};
pub use report::emit_report;
pub use search::{load as load_search, DEFAULT_MAX_RESULTS, MAX_RESULTS, TAVILY_BASE_URL};
pub use slug::slugify_domain;
pub use stage::Stage;
pub use stream::{emit_phase, DeltaSink, PhaseSink, SectionPhase, TeeAdapter};

/// 库内小件（`pub(crate)`：不进对外面，见各自文档）。
pub(crate) use events::emit_note;
