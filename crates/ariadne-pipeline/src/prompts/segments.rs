//! 段常量与清单：`include_str!` 内嵌的 markdown 段 + `manifest.toml` 的读出 + 阶段映射。
//!
//! 段文本是**数据不是代码**（改提示词只动 `crates/ariadne-pipeline/prompts/`），
//! 这里只负责把它们接进代码；清单 ↔ 磁盘 ↔ 代码段集合的一致性由 `super::tests` 强制。

use cos::system_prompt::PromptSection;

use crate::run::Stage;

use super::order::{section, ORDER_CORE, ORDER_ROLE, ORDER_STAGE};

/// 核心纪律段（所有阶段共用，永远排第一）。
///
/// **只放真正跨线共用的纪律**：角色段不在这里——线①是 `gen`、线②是 `trunk`，
/// 共用的 core 里再写一个角色，会让主干 agent 的 system 同时出现两个 `# 角色`
/// 且第一个自称「初始图谱生成 agent」（实测污染）。
pub const CORE: (&str, &str) = ("core", include_str!("../../prompts/core.md"));

/// 初始图谱生成线角色段（线①，角色 `gen`；仅生成线有）。
pub const GEN: (&str, &str) = ("gen", include_str!("../../prompts/gen.md"));

/// 主干陪伴 agent 段（线②，角色 `trunk`）。
pub const TRUNK: (&str, &str) = ("trunk", include_str!("../../prompts/trunk.md"));

/// 教学模式段（线② 主线学习按当前位置注入；见 `chat/learn.rs`）。
///
/// 不是角色段——身份仍由 `trunk` 声明，这里只追加教学纪律。
pub const LEARN: (&str, &str) = ("learn", include_str!("../../prompts/learn.md"));

/// 教学块段（线② 主线与支线共用）：`:::callout` / `:::quiz` / `:::chart` 的语法与限制。
///
/// [LEARN] 只属于主线教学（不接收用户消息），支线也要能输出教学块，所以语法单独成段。
pub const BLOCKS: (&str, &str) = ("blocks", include_str!("../../prompts/blocks.md"));

/// 收束提炼段（换节收束的独立调用，角色 `converge`；见 `chat/converge.rs`）。
pub const CONVERGE: (&str, &str) = ("converge", include_str!("../../prompts/converge.md"));

/// 费曼检查 agent 段（线③，角色 `check`）。
pub const CHECK: (&str, &str) = ("check", include_str!("../../prompts/check.md"));

/// 检索探测子 agent 段（线① 的 fan-out 子角色，角色 `probe`；见 `research/fanout.rs`）。
pub const PROBE: (&str, &str) = ("probe", include_str!("../../prompts/research/probe.md"));

/// rubric 评分员段（P5 迷你评测集；见 `eval/grade.rs`）。
pub const EVAL_GRADE: (&str, &str) = ("eval-grade", include_str!("../../prompts/eval-grade.md"));

/// 阶段段（id, 文本）。
///
/// 线① 的段文件都在 `prompts/research/` 下（一阶段一文件）；该约定由
/// `research/tests.rs::generation_sections_live_under_prompts_research` 断言。
///
/// 可见性 `pub(super)`：段集合的交叉校验（`super::tests`）要用，不进对外面。
pub(super) const DISAMBIGUATE: (&str, &str) = (
    "disambiguate",
    include_str!("../../prompts/research/s1-disambiguate.md"),
);
pub(super) const PLAN: (&str, &str) = ("plan", include_str!("../../prompts/research/plan.md"));
pub(super) const INVESTIGATE: (&str, &str) = (
    "investigate",
    include_str!("../../prompts/research/investigate.md"),
);
pub(super) const BUILD: (&str, &str) =
    ("build", include_str!("../../prompts/research/s4-build.md"));
pub(super) const SPEC: (&str, &str) = ("spec", include_str!("../../prompts/research/spec.md"));
pub(super) const DELIVER: (&str, &str) = (
    "deliver",
    include_str!("../../prompts/research/s5-deliver.md"),
);

/// 课程修订 agent 段（线① 的独立修订步骤，角色 `revise`）。
pub(super) const REVISE: (&str, &str) =
    ("revise", include_str!("../../prompts/research/revise.md"));

/// 课程澄清 agent 段（线① 的独立 grill 步骤，角色 `grill`）。
pub(super) const GRILL: (&str, &str) = ("grill", include_str!("../../prompts/research/grill.md"));

/// 清单里的一个提示词段（`prompts/manifest.toml` 的 `[[section]]`）。
#[derive(Debug, Clone, serde::Deserialize)]
pub struct PromptEntry {
    /// 段 id（渲染时的段名，进日志与 `PromptSections`）。
    pub id: String,
    /// 段文件（相对 `prompts/`）。
    pub file: String,
    /// 所属线：`core` / `generate` / `trunk` / `check`。
    pub line: String,
    /// 线内顺序（1 起连续）。
    pub order: u32,
    /// 是否声明身份（角色段）。每条线恰好一个。
    pub role: bool,
}

/// 清单本体（TOML 的顶层只有 `section` 数组）。
#[derive(serde::Deserialize)]
struct PromptManifest {
    section: Vec<PromptEntry>,
}

/// 读出提示词段清单（编译期内嵌；文本本体由上面的 `include_str!` 提供）。
pub fn manifest() -> Result<Vec<PromptEntry>, String> {
    toml::from_str::<PromptManifest>(include_str!("../../prompts/manifest.toml"))
        .map(|m| m.section)
        .map_err(|e| format!("提示词清单读不动: {e}"))
}

/// 一个阶段的段集合（`core` → 本线角色 → 本阶段段；顺序由 `order` 定）。
pub fn stage_order(stage: Stage) -> Vec<PromptSection> {
    let stage_section = match stage {
        Stage::Disambiguate => DISAMBIGUATE,
        Stage::Plan => PLAN,
        Stage::Investigate => INVESTIGATE,
        Stage::Build => BUILD,
        Stage::Spec => SPEC,
        Stage::Deliver => DELIVER,
    };
    vec![
        section(CORE, ORDER_CORE),
        section(GEN, ORDER_ROLE),
        section(stage_section, ORDER_STAGE),
    ]
}

/// 课程修订的段集合：`core` + `revise`（revise 是角色段）。
///
/// 不复用 `gen` 段：修订不是「初始建图」，两个身份段叠在一起会把模型带回建图口径。
pub fn revision_sections() -> Vec<PromptSection> {
    vec![section(CORE, ORDER_CORE), section(REVISE, ORDER_ROLE)]
}

/// 课程澄清的段集合：`core` + `grill`（grill 是角色段）。
///
/// 不复用 `gen` 段：澄清不建图、不检索，身份是「规划澄清 agent」。
pub fn grill_sections() -> Vec<PromptSection> {
    vec![section(CORE, ORDER_CORE), section(GRILL, ORDER_ROLE)]
}
