//! 提示词「段 + order」编排（用户定调的编排形式）。
//!
//! 每个阶段的 system prompt = **有序段列表**；段是独立的 markdown 片段（`prompts/*.md`），
//! 可单独调换、增删；order 显式声明在 [`stage_order`]，渲染 = 按序拼接（cos
//! `PromptSections::replace` 整套应用）。

use crate::pipeline::Stage;

/// 核心纪律段（所有阶段共用，永远排第一）。
///
/// **只放真正跨线共用的纪律**：角色段不在这里——线①是 `gen`、线②是 `trunk`，
/// 共用的 core 里再写一个角色，会让主干 agent 的 system 同时出现两个 `# 角色`
/// 且第一个自称「初始图谱生成 agent」（实测污染）。
pub const CORE: (&str, &str) = ("core", include_str!("../prompts/core.md"));

/// 初始图谱生成线角色段（线①，角色 `gen`；仅生成线有）。
pub const GEN: (&str, &str) = ("gen", include_str!("../prompts/gen.md"));

/// 主干陪伴 agent 段（线②，角色 `trunk`）。
pub const TRUNK: (&str, &str) = ("trunk", include_str!("../prompts/trunk.md"));

/// 费曼检查 agent 段（线③，角色 `check`）。
pub const CHECK: (&str, &str) = ("check", include_str!("../prompts/check.md"));

/// 阶段段（id, 文本）。
const DISAMBIGUATE: (&str, &str) = (
    "disambiguate",
    include_str!("../prompts/s1-disambiguate.md"),
);
const CALIBRATE: (&str, &str) = ("calibrate", include_str!("../prompts/s2-calibrate.md"));
const RETRIEVE: (&str, &str) = ("retrieve", include_str!("../prompts/s3-retrieve.md"));
const BUILD: (&str, &str) = ("build", include_str!("../prompts/s4-build.md"));
const DELIVER: (&str, &str) = ("deliver", include_str!("../prompts/s5-deliver.md"));

/// 一个阶段的提示词段 order（有序；`core` 恒在首位，随后是本线角色段）。
pub fn stage_order(stage: Stage) -> Vec<(&'static str, &'static str)> {
    let stage_section = match stage {
        Stage::Disambiguate => DISAMBIGUATE,
        Stage::Calibrate => CALIBRATE,
        Stage::Retrieve => RETRIEVE,
        Stage::Build => BUILD,
        Stage::Deliver => DELIVER,
    };
    vec![CORE, GEN, stage_section]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 角色段必须**按线**分开：生成线的 core 里不许再夹一个角色段。
    ///
    /// 回归点：`core.md` 曾以「你是 Ariadne 的『初始图谱生成 agent』」开头，而交流线
    /// 的 system = `[CORE, TRUNK, state]`，于是主干 agent 拿到两个 `# 角色`，
    /// 且第一个自称生成 agent（实测污染，会带偏落卡与锚点口径）。
    #[test]
    fn core_carries_no_role_so_lines_do_not_cross_contaminate() {
        assert!(
            !CORE.1.contains("角色"),
            "core 段不得含角色声明：{}",
            CORE.1
        );
        assert!(
            GEN.1.contains("初始图谱生成 agent"),
            "gen 角色段应声明生成线身份"
        );
        assert!(
            TRUNK.1.contains("主干陪伴 agent"),
            "trunk 段应声明交流线身份"
        );
        assert!(
            CHECK.1.contains("费曼检查 agent"),
            "check 段应声明检查线身份"
        );
    }

    /// 生成线 order：core 在首位，随后本线角色段，再是阶段段。
    #[test]
    fn generation_order_is_core_then_role_then_stage() {
        let order = stage_order(Stage::Build);
        let ids: Vec<&str> = order.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["core", "gen", "build"]);
    }
}
