//! 提示词「段 + order」编排（用户定调的编排形式）。
//!
//! 每个阶段的 system prompt = **有序段列表**；段是独立的 markdown 片段（`prompts/*.md`），
//! 可单独调换、增删；order 显式声明在 [`stage_order`]，渲染 = 按序拼接（cos
//! `PromptSections::replace` 整套应用）。

use crate::pipeline::Stage;

/// 核心纪律段（所有阶段共用，永远排第一）。
pub const CORE: (&str, &str) = ("core", include_str!("../prompts/core.md"));

/// 主干陪伴 agent 段（线②，角色 `trunk`）。
pub const TRUNK: (&str, &str) = ("trunk", include_str!("../prompts/trunk.md"));

/// 阶段段（id, 文本）。
const DISAMBIGUATE: (&str, &str) = ("disambiguate", include_str!("../prompts/s1-disambiguate.md"));
const CALIBRATE: (&str, &str) = ("calibrate", include_str!("../prompts/s2-calibrate.md"));
const RETRIEVE: (&str, &str) = ("retrieve", include_str!("../prompts/s3-retrieve.md"));
const BUILD: (&str, &str) = ("build", include_str!("../prompts/s4-build.md"));
const DELIVER: (&str, &str) = ("deliver", include_str!("../prompts/s5-deliver.md"));

/// 一个阶段的提示词段 order（有序；`core` 恒在首位）。
pub fn stage_order(stage: Stage) -> Vec<(&'static str, &'static str)> {
    let stage_section = match stage {
        Stage::Disambiguate => DISAMBIGUATE,
        Stage::Calibrate => CALIBRATE,
        Stage::Retrieve => RETRIEVE,
        Stage::Build => BUILD,
        Stage::Deliver => DELIVER,
    };
    vec![CORE, stage_section]
}
