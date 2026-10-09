//! 提示词「段 + order」编排（用户定调的编排形式）。
//!
//! 每个阶段的 system prompt = **有序段列表**；段是独立的 markdown 片段
//! （`prompts/*.md`；线① 的阶段段在 `prompts/research/` 下，一阶段一文件），
//! 可单独调换、增删；order 显式声明在 [`stage_order`]，渲染 = 按序拼接（cos
//! `PromptSections::replace` 整套应用）。
//!
//! 段清单（有哪些段 / 属于哪条线 / 线内第几段 / 哪段声明角色）在
//! `prompts/manifest.toml`，由 [`manifest`] 读出；两者的一致性由本文件的单测强制——
//! 加一个 `prompts/**/*.md` 忘了接线，测试会直接红。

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

/// 检索探测子 agent 段（线① 的 fan-out 子角色，角色 `probe`；见 `research/fanout.rs`）。
pub const PROBE: (&str, &str) = ("probe", include_str!("../prompts/research/probe.md"));

/// rubric 评分员段（P5 迷你评测集；见 `eval/grade.rs`）。
pub const EVAL_GRADE: (&str, &str) = ("eval-grade", include_str!("../prompts/eval-grade.md"));

/// 阶段段（id, 文本）。
///
/// 线① 的段文件都在 `prompts/research/` 下（一阶段一文件）；该约定由
/// `research/tests.rs::generation_sections_live_under_prompts_research` 断言。
const DISAMBIGUATE: (&str, &str) = (
    "disambiguate",
    include_str!("../prompts/research/s1-disambiguate.md"),
);
const CALIBRATE: (&str, &str) = (
    "calibrate",
    include_str!("../prompts/research/s2-calibrate.md"),
);
const PLAN: (&str, &str) = ("plan", include_str!("../prompts/research/plan.md"));
const INVESTIGATE: (&str, &str) = (
    "investigate",
    include_str!("../prompts/research/investigate.md"),
);
const BUILD: (&str, &str) = ("build", include_str!("../prompts/research/s4-build.md"));
const SPEC: (&str, &str) = ("spec", include_str!("../prompts/research/spec.md"));
const DELIVER: (&str, &str) = ("deliver", include_str!("../prompts/research/s5-deliver.md"));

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
    toml::from_str::<PromptManifest>(include_str!("../prompts/manifest.toml"))
        .map(|m| m.section)
        .map_err(|e| format!("提示词清单读不动: {e}"))
}

/// 一个阶段的提示词段 order（有序；`core` 恒在首位，随后是本线角色段）。
pub fn stage_order(stage: Stage) -> Vec<(&'static str, &'static str)> {
    let stage_section = match stage {
        Stage::Disambiguate => DISAMBIGUATE,
        Stage::Calibrate => CALIBRATE,
        Stage::Plan => PLAN,
        Stage::Investigate => INVESTIGATE,
        Stage::Build => BUILD,
        Stage::Spec => SPEC,
        Stage::Deliver => DELIVER,
    };
    vec![CORE, GEN, stage_section]
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    use super::*;

    /// 代码里注册的全部段 id（清单必须与它一一对应）。
    fn registered_ids() -> BTreeSet<&'static str> {
        [
            CORE,
            GEN,
            TRUNK,
            CHECK,
            PROBE,
            EVAL_GRADE,
            DISAMBIGUATE,
            CALIBRATE,
            PLAN,
            INVESTIGATE,
            BUILD,
            SPEC,
            DELIVER,
        ]
        .iter()
        .map(|(id, _)| *id)
        .collect()
    }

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
        assert!(PROBE.1.contains("检索探测"), "probe 段应声明探测子身份");
    }

    /// 生成线 order：core 在首位，随后本线角色段，再是阶段段。
    #[test]
    fn generation_order_is_core_then_role_then_stage() {
        let order = stage_order(Stage::Build);
        let ids: Vec<&str> = order.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["core", "gen", "build"]);
    }

    /// 收集 `prompts/` 下的段文件（**递归**：线① 的段在 `prompts/research/` 子目录里），
    /// 返回相对 `prompts/` 的路径。
    fn md_files_on_disk(dir: &Path) -> BTreeSet<String> {
        fn walk(dir: &Path, prefix: &str, out: &mut BTreeSet<String>) {
            for entry in std::fs::read_dir(dir)
                .expect("prompts 目录应可读")
                .filter_map(|e| e.ok())
            {
                let name = entry.file_name().to_string_lossy().to_string();
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, &format!("{prefix}{name}/"), out);
                } else if name.ends_with(".md") {
                    out.insert(format!("{prefix}{name}"));
                }
            }
        }
        let mut out = BTreeSet::new();
        walk(dir, "", &mut out);
        out
    }

    /// 磁盘上的每个 `prompts/**/*.md` 都要在清单里，反之清单里的文件必须存在。
    #[test]
    fn manifest_matches_files_on_disk() {
        let entries = manifest().expect("清单应能解析");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("prompts");
        let on_disk = md_files_on_disk(&dir);
        let listed: BTreeSet<String> = entries.iter().map(|e| e.file.clone()).collect();
        assert_eq!(
            on_disk, listed,
            "prompts/ 下的 .md 与 manifest.toml 不一致：新增或删除段文件必须同步清单"
        );
    }

    /// 清单的 id 集合必须与代码里注册的段一一对应。
    #[test]
    fn manifest_ids_match_registered_sections() {
        let entries = manifest().expect("清单应能解析");
        let listed: BTreeSet<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            listed,
            registered_ids(),
            "manifest.toml 与 prompts.rs 的段集合不一致"
        );
    }

    /// 每条线内部的 order 必须从 1 连续；且**恰好一个角色段**，core 线不是角色。
    #[test]
    fn each_line_has_continuous_order_and_one_role() {
        let entries = manifest().expect("清单应能解析");
        let mut by_line: BTreeMap<&str, Vec<&PromptEntry>> = BTreeMap::new();
        for e in &entries {
            by_line.entry(e.line.as_str()).or_default().push(e);
        }
        for (line, list) in &by_line {
            let mut orders: Vec<u32> = list.iter().map(|e| e.order).collect();
            orders.sort_unstable();
            let expected: Vec<u32> = (1..=list.len() as u32).collect();
            assert_eq!(orders, expected, "线 {line} 的 order 必须从 1 连续");
            let roles = list.iter().filter(|e| e.role).count();
            if *line == "core" {
                assert_eq!(roles, 0, "core 段不得是角色段");
            } else {
                assert_eq!(roles, 1, "线 {line} 应恰好有一个角色段");
            }
        }
    }

    /// `stage_order` 的段序必须与清单对得上：`gen` 先于所有阶段段，
    /// 阶段段的先后与 `Stage` 的管线顺序一致，且每个阶段实际拼的是 `core + gen + 本阶段`。
    #[test]
    fn generation_order_follows_manifest() {
        let entries = manifest().expect("清单应能解析");
        let order_of = |id: &str| -> u32 {
            entries
                .iter()
                .find(|e| e.id == id)
                .unwrap_or_else(|| panic!("清单缺少段 {id}"))
                .order
        };

        let stages = [
            (Stage::Disambiguate, "disambiguate"),
            (Stage::Calibrate, "calibrate"),
            (Stage::Plan, "plan"),
            (Stage::Investigate, "investigate"),
            (Stage::Build, "build"),
            (Stage::Spec, "spec"),
            (Stage::Deliver, "deliver"),
        ];

        assert!(
            order_of("gen") < order_of("disambiguate"),
            "角色段 gen 应排在所有阶段段之前"
        );
        for pair in stages.windows(2) {
            let (_, before) = pair[0];
            let (_, after) = pair[1];
            assert!(
                order_of(before) < order_of(after),
                "阶段段顺序应与管线一致：{before} 应排在 {after} 之前"
            );
        }
        for (stage, id) in stages {
            let ids: Vec<&str> = stage_order(stage).iter().map(|(i, _)| *i).collect();
            assert_eq!(ids, ["core", "gen", id], "阶段 {id} 的段序不对");
        }
    }
}
