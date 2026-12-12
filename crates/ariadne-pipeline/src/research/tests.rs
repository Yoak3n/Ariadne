//! 线① 编排的回归测试：**阶段表的唯一定义处**不能被绕过。
//!
//! 这里的断言都是「加了阶段却忘了改表」这类漏改的探针——
//! 与 `prompts.rs` 里「清单 ↔ 代码段集合」的交叉校验是同一套思路。

use super::stages::{Sink, STAGES};
use crate::db::StateDb;
use crate::prompts;
use crate::run::Stage;

/// 构建阶段只拿图谱工具：没有落卡 / 计划 / 规格工具（工具面收窄是硬约束）。
#[test]
fn build_stage_tool_face_is_graph_only() {
    let allowed = super::stages::domain_tools(Stage::Build);
    assert!(allowed.contains(&"submit_graph"));
    assert!(allowed.contains(&"finish_graph"));
    for tool in [
        "write_card",
        "submit_plan",
        "close_step",
        "submit_course_title",
        "submit_chapter_spec",
        "spawn_research",
        "submit_course_revision",
    ] {
        assert!(!allowed.contains(&tool), "构建阶段不应暴露 {tool}");
    }
}

/// 消歧任务消息要求先提交课程名；计划阶段用的是推断后的课程名。
#[test]
fn disambiguate_asks_for_title_and_plan_uses_it() {
    let disambiguate = super::task::stage_task(
        "我想在两周内上手 Python 异步编程",
        Stage::Disambiguate,
        &[],
        ".",
        &[],
        "",
        "",
        "",
    );
    assert!(disambiguate.contains("用户的学习需求"));
    assert!(disambiguate.contains("submit_course_title"));

    let plan = super::task::stage_task("Python 异步编程", Stage::Plan, &[], ".", &[], "", "", "");
    assert!(plan.contains("领域：Python 异步编程"));
}

/// 续跑：没有 `title` 时补跑消歧；已有 `title` 才跳过。
#[test]
fn resume_skips_disambiguate_only_after_naming() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("我想学异步").unwrap();
    assert!(
        super::resume::resume_skip(&db, &dom, Stage::Disambiguate).is_none(),
        "未命名时应补跑消歧"
    );
    db.set_domain_title(&dom, "Python 异步编程").unwrap();
    assert!(
        super::resume::resume_skip(&db, &dom, Stage::Disambiguate).is_some(),
        "已命名应跳过消歧"
    );
}

/// 编排表必须与 `Stage::ALL` **一一对应且同序**：加阶段不能只改枚举。
#[test]
fn stage_table_covers_pipeline_in_order() {
    let from_table: Vec<Stage> = STAGES.iter().map(|s| s.stage).collect();
    assert_eq!(
        from_table,
        Stage::ALL.to_vec(),
        "research/stages.rs 的编排表与 Stage::ALL 不一致（加/删阶段要同步改表）"
    );
}

/// 阶段产出去处与预期一致：计划落库 / 步骤循环 / 图谱落库各就各位。
#[test]
fn sinks_are_declared_per_stage() {
    for spec in &STAGES {
        let expected = match spec.stage {
            Stage::Plan => Sink::Plan,
            Stage::Investigate => Sink::Steps,
            Stage::Build => Sink::Graph,
            Stage::Spec => Sink::Specs,
            Stage::Disambiguate | Stage::Deliver => Sink::Signal,
        };
        assert_eq!(
            spec.sink,
            expected,
            "阶段「{}」的产出去处与预期不符",
            spec.stage.id()
        );
    }
}

/// 每个阶段的提示词段都必须是 `core + 本线角色段 + 阶段段`，且段序走刻度。
#[test]
fn every_stage_keeps_core_role_stage_shape() {
    for spec in &STAGES {
        let sections = prompts::stage_order(spec.stage);
        let ids: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
        let orders: Vec<i32> = sections.iter().map(|s| s.order).collect();
        assert_eq!(
            ids,
            ["core", "gen", spec.stage.id()],
            "阶段「{}」的提示词段序不再是 core + gen + 阶段段",
            spec.stage.id()
        );
        assert_eq!(
            orders,
            [
                prompts::ORDER_CORE,
                prompts::ORDER_ROLE,
                prompts::ORDER_STAGE
            ],
            "阶段「{}」的段序没走刻度",
            spec.stage.id()
        );
        assert!(
            prompts::validate_line(&sections).is_ok(),
            "阶段「{}」的段集合不自洽",
            spec.stage.id()
        );
    }
}

/// 阶段段必须是**线内材料**：生成线的阶段段文件都登记在 `prompts/research/` 下
/// （角色段 `gen.md` 例外，它跨阶段共用）。
#[test]
fn generation_stage_sections_live_under_prompts_research() {
    let entries = prompts::manifest().expect("清单应能解析");
    for entry in entries.iter().filter(|e| e.line == "generate" && !e.role) {
        assert!(
            entry.file.starts_with("research/"),
            "生成线阶段段 {} 的材料应放在 prompts/research/ 下，实际是 {}",
            entry.id,
            entry.file
        );
    }
}
