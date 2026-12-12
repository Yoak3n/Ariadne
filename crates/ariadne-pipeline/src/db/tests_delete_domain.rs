//! 课程级硬删除（ADR-0017）的库侧测试：全表级联、另一个域不受影响、
//! 回收站里的行一并清掉、同名两行只删指定行。

use super::tests_fixture::{card, sample_spec};
use super::write_spec::ChapterSpecInput;
use super::*;

/// 建一个覆盖全部 14 张表的域，返回 (域 id, 标签→行 id)。
fn seed(db: &StateDb, name: &str) -> (String, std::collections::HashMap<String, String>) {
    let domain_id = db.ensure_domain(name).unwrap();
    let graph = db.insert_graph(&domain_id, &sample_spec(), "gen").unwrap();
    db.flush_cards(
        &domain_id,
        &[card("装饰器", "语言基础", 1)],
        &graph.label_ids,
    )
    .unwrap();
    db.record_signal(
        &domain_id,
        "check_error",
        Some("结构"),
        "示例信号",
        Some("1"),
    )
    .unwrap();
    db.insert_plan_with_steps(&domain_id, &[("先查什么".into(), None)])
        .unwrap();
    let node = graph.label_ids.get("语言基础").unwrap().clone();
    db.upsert_chapter_spec(&domain_id, &spec(&node)).unwrap();
    (domain_id, graph.label_ids)
}

fn spec(node_id: &str) -> ChapterSpecInput {
    ChapterSpecInput {
        node_id: node_id.to_string(),
        role: "节".to_string(),
        order_index: 1,
        objectives: vec!["能说清 X".to_string()],
        scope_in: vec!["X 的定义".to_string()],
        scope_out: vec!["X 的实现".to_string()],
        prereqs: vec![],
        terms: vec!["venv".to_string()],
        evidence_ids: vec![],
        length_budget: None,
        acceptance: vec!["能复述 X".to_string()],
        status: "ready".to_string(),
    }
}

/// 概览的 11 个计数（Overview 没派生 PartialEq）。
fn counts(o: &Overview) -> [i64; 11] {
    [
        o.domain,
        o.node,
        o.edge,
        o.source,
        o.node_source,
        o.term,
        o.term_prereq,
        o.path_state,
        o.path_entry,
        o.behavior_signal,
        o.card,
    ]
}

#[test]
fn delete_removes_all_rows_but_keeps_another_domain() {
    let db = StateDb::open_in_memory().unwrap();
    let (a, labels) = seed(&db, "甲");
    let (b, _) = seed(&db, "乙");
    let before_b = counts(&db.overview(&b).unwrap());

    // 回收站里的行也要一起清掉（硬删除没有「留档」）。
    db.retire_node(labels.get("标准库").unwrap(), "测试撤下")
        .unwrap();
    let card_id = db.list_cards(&a).unwrap()[0].id.clone();
    db.retire_card(&card_id, "测试撤下").unwrap();

    let report = db.delete_domain(&a).unwrap();
    assert_eq!(report.nodes, 3);
    assert_eq!(report.edges, 1);
    assert_eq!(report.sources, 1);
    assert_eq!(report.node_sources, 1);
    assert_eq!(report.terms, 2);
    assert_eq!(report.term_prereqs, 1);
    assert_eq!(report.term_aliases, 1);
    assert_eq!(report.path_states, 1);
    assert_eq!(report.path_entries, 1);
    assert_eq!(report.signals, 1);
    assert_eq!(report.plans, 1);
    assert_eq!(report.steps, 1);
    assert_eq!(report.cards, 1);
    assert_eq!(report.chapter_specs, 1);

    assert_eq!(counts(&db.overview(&a).unwrap()), [0; 11]);
    assert!(db.active_plan(&a).unwrap().is_none());
    assert!(db.list_chapter_specs(&a).unwrap().is_empty());
    assert!(db.list_domains().unwrap().iter().all(|d| d.id != a));
    assert_eq!(db.trash(&a).unwrap().nodes.len(), 0);
    assert_eq!(db.trash(&a).unwrap().cards.len(), 0);

    assert_eq!(counts(&db.overview(&b).unwrap()), before_b);
    assert!(db.delete_domain(&a).is_err(), "同一行不能删两次");
}

#[test]
fn delete_unknown_domain_errors_without_touching_data() {
    let db = StateDb::open_in_memory().unwrap();
    let (domain_id, _) = seed(&db, "甲");
    assert!(db.delete_domain("dom_不存在").is_err());
    assert_eq!(db.overview(&domain_id).unwrap().node, 3);
}

#[test]
fn delete_one_of_two_same_name_domains_keeps_the_other() {
    let db = StateDb::open_in_memory().unwrap();
    let (first, _) = seed(&db, "同名");
    let (second, _) = seed(&db, "同名");
    db.delete_domain(&first).unwrap();
    assert_eq!(
        db.find_domain_id("同名").unwrap().as_deref(),
        Some(second.as_str())
    );
    assert_eq!(db.overview(&second).unwrap().node, 3);
}
