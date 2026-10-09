//! `prompts` 的测试：清单 ↔ 文件 ↔ 代码段集合的三方交叉校验 + 段序刻度。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cos::system_prompt::PromptSection;

use super::segments::{BUILD, CALIBRATE, DELIVER, DISAMBIGUATE, INVESTIGATE, PLAN, SPEC};
use super::*;
use crate::pipeline::Stage;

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

/// 生成线段集合：core 在最先（段序最小），随后本线角色段，再是阶段段。
#[test]
fn generation_order_is_core_then_role_then_stage() {
    let sections = stage_order(Stage::Build);
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["core", "gen", "build"]);
    let orders: Vec<i32> = sections.iter().map(|s| s.order).collect();
    assert_eq!(orders, [ORDER_CORE, ORDER_ROLE, ORDER_STAGE]);
}

/// 段序是显式数字：往中间插段只挑空档，不必动别的段。
#[test]
fn explicit_order_leaves_room_to_insert() {
    let mut sections = stage_order(Stage::Build);
    sections.push(PromptSection::new(
        "boundary",
        15,
        "边界纪律（插在 core 与角色段之间）",
    ));
    assert!(validate_line(&sections).is_ok());
    let mut sorted = sections.clone();
    sorted.sort_by_key(|section| section.order);
    let names: Vec<&str> = sorted.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["core", "boundary", "gen", "build"]);
}

/// 校验器拦得住：空段集、丢 core、段序重复、空文本。
#[test]
fn validate_line_rejects_broken_sets() {
    assert!(validate_line(&[]).is_err(), "空段集应拒");

    let no_core = vec![section(GEN, ORDER_ROLE), section(BUILD, ORDER_STAGE)];
    assert!(
        validate_line(&no_core).is_err(),
        "段序最小的不是 core（丢了纪律段）应拒"
    );

    let dup_order = vec![
        section(CORE, ORDER_CORE),
        PromptSection::new("role", ORDER_CORE, "抢同一个段序"),
    ];
    assert!(validate_line(&dup_order).is_err(), "段序重复应拒");

    let dup_name = vec![
        section(CORE, ORDER_CORE),
        PromptSection::new("core", ORDER_ROLE, "换个序但同名"),
    ];
    assert!(validate_line(&dup_name).is_err(), "段名重复应拒");

    let empty_text = vec![
        section(CORE, ORDER_CORE),
        PromptSection::new("role", ORDER_ROLE, "   "),
    ];
    assert!(validate_line(&empty_text).is_err(), "空文本应拒");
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
        let sections = stage_order(stage);
        let ids: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(ids, ["core", "gen", id], "阶段 {id} 的段序不对");
    }
}
