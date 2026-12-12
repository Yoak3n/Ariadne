//! 术语别名与提及读侧的关键路径单测。
//!
//! 扫描算法本身在 [`crate::term_scan`]；这里验证「取哪些宿主文本、跳过自身、
//! 按宿主去重、别名也能命中」这几条数据口径。

use super::tests_fixture::{card, row_of};
use super::*;

/// 含概述 / 别名 / 规格 / 卡片的最小图谱。
fn seed(db: &StateDb) -> (String, String, String) {
    let spec: crate::graph::GraphSpec = serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"Python 入门","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"语言基础","parent":"R","depth":2,"evidence":"属推断待验",
              "summary":"venv 是独立环境"},
             {"id":"B","label":"标准库","parent":"R","depth":2,"evidence":"属推断待验",
              "summary":"virtualenv 与 venv 的关系"}],
           "terms":[{"term":"venv","aliases":["virtualenv"],"definition":"每个项目一个独立包目录",
                     "familiarity":"没见过","node":"A"}]}"#,
    )
    .unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &spec, "gen").unwrap();
    let a = row_of(&g, "语言基础");
    let b = row_of(&g, "标准库");
    (dom, a, b)
}

#[test]
fn aliases_are_written_and_read_back() {
    let db = StateDb::open_in_memory().unwrap();
    let (dom, ..) = seed(&db);
    let terms = db.list_terms(&dom).unwrap();
    let venv = terms.iter().find(|t| t.term == "venv").unwrap();
    assert_eq!(venv.aliases, vec!["virtualenv".to_string()]);
}

#[test]
fn mentions_skip_own_node_and_match_alias_elsewhere() {
    let db = StateDb::open_in_memory().unwrap();
    let (dom, a, b) = seed(&db);
    let mentions = db.term_mentions(&dom).unwrap();

    let venv: Vec<&TermMentionRow> = mentions.iter().filter(|m| m.term == "venv").collect();
    assert!(!venv.is_empty());
    // 主节点 A 的概述不再重复算「被提到」。
    assert!(venv.iter().all(|m| m.host_id != a));
    // B 的概述通过别名命中。
    let node_hit = venv
        .iter()
        .find(|m| m.host_kind == "node")
        .expect("B 的概述应命中别名");
    assert_eq!(node_hit.host_id, b);
    assert_eq!(node_hit.node_id.as_deref(), Some(b.as_str()));
    assert!(
        node_hit.snippet.contains("virtualenv"),
        "{}",
        node_hit.snippet
    );
}

#[test]
fn mentions_cover_spec_fields_and_cards() {
    let db = StateDb::open_in_memory().unwrap();
    let (dom, _, b) = seed(&db);
    db.upsert_chapter_spec(
        &dom,
        &ChapterSpecInput {
            node_id: b.clone(),
            role: "节".into(),
            order_index: 0,
            objectives: vec!["理解 venv 的隔离".into()],
            scope_in: vec!["virtualenv 的用法".into()],
            scope_out: vec!["pip 的历史".into()],
            prereqs: Vec::new(),
            terms: vec!["venv".into()],
            evidence_ids: Vec::new(),
            length_budget: None,
            acceptance: vec!["能解释 venv".into()],
            status: "ready".into(),
        },
    )
    .unwrap();

    let mut card_hit = card("环境隔离", "标准库", 1);
    card_hit.one_line = "venv 让每个项目互不污染".into();
    let mut own_card = card("venv", "语言基础", 1);
    own_card.one_line = "venv 是独立环境".into();
    db.flush_cards(&dom, &[card_hit, own_card], &db.label_ids(&dom).unwrap())
        .unwrap();

    let mentions = db.term_mentions(&dom).unwrap();
    let venv: Vec<&TermMentionRow> = mentions.iter().filter(|m| m.term == "venv").collect();

    let spec_fields: Vec<&str> = venv
        .iter()
        .filter(|m| m.host_kind == "spec")
        .map(|m| m.field.as_str())
        .collect();
    assert!(spec_fields.contains(&"学习目标"));
    assert!(spec_fields.contains(&"讲什么"));
    assert!(spec_fields.contains(&"验收点"));
    assert!(!spec_fields.contains(&"不讲什么"), "没提到的字段不应出现");

    let cards: Vec<&TermMentionRow> = venv
        .iter()
        .copied()
        .filter(|m| m.host_kind == "card")
        .collect();
    assert_eq!(cards.len(), 1, "讲词条本身的卡片不应算提及：{cards:?}");
    assert_eq!(cards[0].host_label, "环境隔离");
    assert_eq!(cards[0].node_id.as_deref(), Some(b.as_str()));
    assert!(cards[0].snippet.contains("venv"));
}

#[test]
fn empty_domain_has_no_mentions() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("空课").unwrap();
    assert!(db.term_mentions(&dom).unwrap().is_empty());
}
