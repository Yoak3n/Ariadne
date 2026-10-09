//! 线① 的**编排单点**：阶段表 + 阶段提示词段的应用。
//!
//! 以前「有哪些阶段、产出落到哪」散在 `cli/generate.rs` 的阶段循环里——加一个阶段要同时
//! 改 `Stage` 枚举、`prompts::stage_order` 和循环里的 `if`，三处漏一处没人发现。
//! 现在这些声明收在一张表里：与 [`Stage::ALL`] 的同序一致性由 `research/tests.rs` 兜住。
//!
//! 产出去处由 [`Sink`] 声明：信号 / 计划落库（Plan）/ 步骤循环（Steps）/ 图谱落库（Graph）。
//! 后续切片会在 [`StageSpec`] 上加「工具面 / 预算」，但**表仍是唯一声明处**——
//! 不要在别处再写一遍阶段分支。

use cos::system_prompt::{PromptSection, PromptSections};

use crate::pipeline::Stage;
use crate::prompts;

/// 阶段产出的去处。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sink {
    /// 只产生正文与行为信号（消歧 / 校准 / 交付）。
    Signal,
    /// `submit_plan` 的收集 → 研究计划落库（研究计划阶段）。
    Plan,
    /// 有界循环：取第一个未完成 step 逐条执行 → `research_step` 状态落库（检索执行阶段）。
    Steps,
    /// 正文是结构化图谱块：走工具层校验后落库（构建）。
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
pub(super) const STAGES: [StageSpec; 7] = [
    StageSpec {
        stage: Stage::Disambiguate,
        sink: Sink::Signal,
    },
    StageSpec {
        stage: Stage::Calibrate,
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

/// 应用某一阶段的提示词段（core + 本线角色段 + 阶段段）。
///
/// `PromptSections::replace` 是**整套替换**，所以按 [`prompts::stage_order`] 的 order
/// 重新铺一遍。段序的唯一定义在 `prompts::stage_order` + `prompts/manifest.toml`
/// （两者的一致性由 `prompts.rs` 的单测交叉校验）。
pub(super) fn apply_sections(sections: &PromptSections, stage: Stage) {
    sections.replace(
        prompts::stage_order(stage)
            .into_iter()
            .map(|(name, text)| PromptSection {
                name: name.to_string(),
                text: text.to_string(),
            })
            .collect(),
    );
}
