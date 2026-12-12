//! 线①（生成线）：把「一次生成」拆成**可声明**的阶段编排。
//!
//! 与 [`crate::check`]、[`crate::chat`] 平级——**编排属于领域层，`cli/` 只做参数适配**。
//! 目录即材料清单：
//!
//! | 文件 | 是什么材料 |
//! |---|---|
//! | [`stages`] | **编排单点**：阶段表（阶段 → 产出去处），阶段段在装配时取 `stage_order` |
//! | [`prepare`] | 输入准备：状态库 / 课程目录 / LLM 设置 / 检索与浏览器 / 工作区 / 参考资料 |
//! | [`stage_agent`] | 一阶段一会话：按阶段装配 agent、会话文件 `sessions/<slug>/<label>.jsonl` |
//! | [`run`] | 主流程：骨架 \| 六阶段（每阶段独立会话）→ 落库 → 收尾报告 |
//! | [`resume`] | 断点续跑的路由：领域行解析 / 阶段跳过判据（会话不跨 run 续载） |
//! | [`turn`] | 单阶段一轮：空正文兜底 + 阶段行为信号（`<session_id>#<seq>` 指针） |
//! | [`plan`] | 计划阶段出口：`submit_plan` 收集 → 研究计划落库（P2） |
//! | [`investigate`] | 检索执行有界循环：每步一个会话，取第一个未完成 step 逐条收尾（P2） |
//! | [`build`] | 图谱 JSON → 工具层校验 → 落库 + 轮末 flush |
//! | [`build_retry`] | 构建打回重做：违规清单回给模型，有界重试 |
//! | [`task`] | 每阶段的任务消息（提示词是数据，任务消息层在这里） |
//! | [`spec`] | 分章规格阶段：图依赖校验（同形/有序/层级分明）+ 幂等落库（P3） |
//! | [`revise`] | 课程修订：按用户要求改节点 + 规格（干跑 / 预览 / 备份后应用；重开课程） |
//! | [`fanout`] | coverage 型子探测的受控派发（P5 切片一；scope 父子接线在此真实发生） |
//!
//! 提示词文本不在这个 crate 目录结构里另存一份：段文件在
//! `crates/ariadne-pipeline/prompts/`（生成线各段在 `prompts/research/`），
//! 由 [`crate::prompts`] 编译期内嵌、`prompts/manifest.toml` 登记。

mod budget;
mod build;
mod build_retry;
mod fanout;
mod framework;
mod grill;
mod investigate;
mod outline;
mod params;
mod plan;
mod prepare;
mod references;
mod resume;
mod revise;
mod run;
mod settle;
mod spec;
mod spec_fill;
mod spec_task;
mod stage_agent;
mod stages;
mod task;
mod textbook;
mod title;
mod turn;

#[cfg(test)]
mod build_tests;
#[cfg(test)]
mod fanout_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod spec_tests;
#[cfg(test)]
mod tests;

pub use ariadne_agent::domain::{
    validate_answer, validate_draft, validate_form, AskAnswer, AskForm, AskItemAnswer, AskQuestion,
    AskQuestionKind, AskSink, CourseRevisionSubmission, DraftNode as FrameworkNode, FrameworkDraft,
    LearningBrief,
};
pub use budget::Budget;
pub use framework::{framework_digest, render_framework};
pub use grill::{grill_turn, GrillParams, GrillReply};
pub use outline::{
    parse_outline, parse_outline_document, parse_outline_file, seed_framework, SeedParams,
};
pub use params::Params;
pub use references::ReferenceInput;
pub use revise::{
    apply_revision, plan_revision, restart_course, DryRunReport, RestartReport, ReviseParams,
    RevisionApplied, RevisionPlanResult,
};
pub use run::run;
pub use spec_fill::{fill_specs, SpecFillParams, SpecFillReport};
