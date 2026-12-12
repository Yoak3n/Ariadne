//! 线① 的**编排单点**：阶段表。
//!
//! 以前「有哪些阶段、产出落到哪」散在 `cli/generate.rs` 的阶段循环里——加一个阶段要同时
//! 改 `Stage` 枚举、`prompts::stage_order` 和循环里的 `if`，三处漏一处没人发现。
//! 现在这些声明收在一张表里：与 [`Stage::ALL`] 的同序一致性由 `research/tests.rs` 兜住。
//!
//! 产出去处由 [`Sink`] 声明：信号 / 计划落库（Plan）/ 步骤循环（Steps）/ 图谱落库（Graph）。
//! 阶段提示词段不在这里切换——拆会话后每个阶段在装配时直接取
//! [`crate::prompts::stage_order`]（见 `stage_agent.rs`），不需要运行时整套替换。
//! 后续切片会在 [`StageSpec`] 上加「工具面 / 预算」，但**表仍是唯一声明处**——
//! 不要在别处再写一遍阶段分支。

use crate::run::Stage;

/// 阶段产出的去处。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sink {
    /// 只产生正文与行为信号（消歧 / 交付）。
    Signal,
    /// `submit_plan` 的收集 → 研究计划落库（研究计划阶段）。
    Plan,
    /// 有界循环：取第一个未完成 step 逐条执行 → `research_step` 状态落库（检索执行阶段）。
    Steps,
    /// `submit_graph` 收集 → 工具层结构/证据校验 → 图谱落库（构建阶段）。
    Graph,
    /// `submit_chapter_spec` 的收集 → 图依赖校验 → 分章规格落库（分章规格阶段）。
    Specs,
}

/// 一个阶段的编排声明。
#[derive(Debug, Clone, Copy)]
pub(super) struct StageSpec {
    /// 阶段。
    pub(super) stage: Stage,
    /// 产出去处。
    pub(super) sink: Sink,
}

/// 编排表（数组序 = 执行序）。
pub(super) const STAGES: [StageSpec; 6] = [
    StageSpec {
        stage: Stage::Disambiguate,
        sink: Sink::Signal,
    },
    StageSpec {
        stage: Stage::Plan,
        sink: Sink::Plan,
    },
    StageSpec {
        stage: Stage::Investigate,
        sink: Sink::Steps,
    },
    StageSpec {
        stage: Stage::Build,
        sink: Sink::Graph,
    },
    StageSpec {
        stage: Stage::Spec,
        sink: Sink::Specs,
    },
    StageSpec {
        stage: Stage::Deliver,
        sink: Sink::Signal,
    },
];

/// 本阶段允许的**领域工具**（通用文件 / 网络工具始终保留）。
///
/// 工具面收窄是硬约束：不靠提示词让模型「别落卡 / 别写计划」，直接不给这些工具。
/// 新增领域工具时把它加进 `assemble::setup::DOMAIN_TOOL_NAMES`，否则会被当成
/// 通用工具放行到所有阶段。
pub(super) fn domain_tools(stage: Stage) -> &'static [&'static str] {
    match stage {
        Stage::Disambiguate => &["submit_course_title", "ask_user"],
        Stage::Plan => &["submit_plan", "ask_user"],
        Stage::Investigate => &["close_step", "spawn_research", "ask_user"],
        // 构建只交图谱：没有 write_card / 计划 / 规格工具，避免模型先跑去干别的。
        Stage::Build => &["submit_graph", "finish_graph", "ask_user"],
        Stage::Spec => &["submit_chapter_spec"],
        // 交付阶段读成品图并补卡（图谱已落库，view_tree 不在本工具面）。
        Stage::Deliver => &["write_card"],
    }
}
