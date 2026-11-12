//! 研究计划（P2 计划即状态）的库侧测试。

use super::*;

/// 计划落库 → 步骤按序、均 pending；取最新一份。
#[test]
fn plan_inserts_steps_in_order_as_pending() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("计划域").unwrap();

    let insert = db
        .insert_plan_with_steps(
            &domain_id,
            &[
                ("第一个子问题".to_string(), Some("检索式 A".to_string())),
                ("第二个子问题".to_string(), None),
            ],
        )
        .unwrap();
    assert_eq!(insert.step_count, 2);

    let plan = db.active_plan(&domain_id).unwrap().expect("应有计划");
    assert_eq!(plan.id, insert.plan_id);
    let steps = db.list_steps(&plan.id).unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].seq, 1);
    assert_eq!(steps[0].status, "pending");
    assert_eq!(steps[0].search_hint.as_deref(), Some("检索式 A"));
    assert_eq!(steps[1].seq, 2);
}

/// 「取第一个未完成 step」的全部分支：跳 completed，running 也算未完成。
#[test]
fn first_unfinished_step_skips_completed() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("续跑域").unwrap();
    let insert = db
        .insert_plan_with_steps(
            &domain_id,
            &[
                ("一".to_string(), None),
                ("二".to_string(), None),
                ("三".to_string(), None),
            ],
        )
        .unwrap();
    let steps = db.list_steps(&insert.plan_id).unwrap();

    // 全 pending → 第一条
    assert_eq!(
        db.first_unfinished_step(&insert.plan_id)
            .unwrap()
            .unwrap()
            .seq,
        1
    );

    // 完成第一条 → 第二条
    assert!(db.close_step(&steps[0].id, "completed", "搞定").unwrap());
    assert_eq!(
        db.first_unfinished_step(&insert.plan_id)
            .unwrap()
            .unwrap()
            .seq,
        2
    );

    // running 也算未完成（中断重跑会重新拾起）
    assert!(db.mark_step_running(&steps[1].id).unwrap());
    assert_eq!(
        db.first_unfinished_step(&insert.plan_id)
            .unwrap()
            .unwrap()
            .seq,
        2
    );

    // 第二条 blocked、第三条 completed → 无未完成
    assert!(db.close_step(&steps[1].id, "blocked", "做不动").unwrap());
    assert!(db.close_step(&steps[2].id, "completed", "搞定").unwrap());
    assert!(db.first_unfinished_step(&insert.plan_id).unwrap().is_none());

    // 未覆盖清单 = blocked（completed 不进）
    let uncovered = db.uncovered_steps(&insert.plan_id).unwrap();
    assert_eq!(uncovered.len(), 1);
    assert_eq!(uncovered[0].status, "blocked");

    // 概览
    let summary = db.plan_summary(&domain_id).unwrap().unwrap();
    assert_eq!(
        (summary.total, summary.completed, summary.blocked),
        (3, 2, 1)
    );
}

/// 同一领域再落一份计划：active_plan 取最新，旧计划的步骤不串。
#[test]
fn newest_plan_wins_and_history_kept() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("重规划域").unwrap();
    let first = db
        .insert_plan_with_steps(&domain_id, &[("旧".to_string(), None)])
        .unwrap();
    let second = db
        .insert_plan_with_steps(&domain_id, &[("新".to_string(), None)])
        .unwrap();

    let active = db.active_plan(&domain_id).unwrap().unwrap();
    assert_eq!(active.id, second.plan_id);
    assert_eq!(
        db.list_steps(&first.plan_id).unwrap().len(),
        1,
        "历史计划仍可查"
    );
    assert_eq!(db.list_steps(&second.plan_id).unwrap()[0].question, "新");
}

/// 未知 step id：close 返回 false 而不是报错（编排层据此留痕忽略）。
#[test]
fn closing_unknown_step_is_a_noop() {
    let db = StateDb::open_in_memory().unwrap();
    assert!(!db.close_step("stp_不存在", "completed", "x").unwrap());
}

/// 续跑只重新拾起「预算熔断」的 blocked；非预算原因的 blocked 不动。
#[test]
fn reopen_budget_blocked_steps_only_touches_budget_blocks() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("续跑域").unwrap();
    let insert = db
        .insert_plan_with_steps(
            &domain_id,
            &[
                ("一".to_string(), None),
                ("二".to_string(), None),
                ("三".to_string(), None),
            ],
        )
        .unwrap();
    let steps = db.list_steps(&insert.plan_id).unwrap();
    db.close_step(&steps[0].id, "blocked", "预算熔断：墙钟到顶（100s/80s）")
        .unwrap();
    db.close_step(&steps[1].id, "blocked", "没有检索后端，无法真检索")
        .unwrap();
    db.close_step(&steps[2].id, "completed", "搞定").unwrap();

    assert_eq!(db.reopen_budget_blocked_steps(&insert.plan_id).unwrap(), 1);
    let steps = db.list_steps(&insert.plan_id).unwrap();
    assert_eq!(steps[0].status, "pending");
    assert!(
        steps[0]
            .execution_res
            .as_deref()
            .is_some_and(|res| res.contains("重新拾起")),
        "续跑要留下拾起痕迹"
    );
    assert_eq!(steps[1].status, "blocked", "非预算 blocked 不重试");
    assert_eq!(steps[2].status, "completed");
    assert_eq!(
        db.first_unfinished_step(&insert.plan_id)
            .unwrap()
            .unwrap()
            .seq,
        1,
        "拾起后 first_unfinished_step 应能取到它"
    );
}
