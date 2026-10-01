//! 写入与读侧的关键路径单测：11 表写入、幂等重开、分布、快照、依据等级与术语出处。
//!
//! 编辑与处置见 [`super::tests_edit`]；夹具见 [`super::tests_fixture`]。

use super::tests_fixture::{card, sample_cards, sample_spec};
use super::*;

#[test]
fn schema_applies_and_domain_inserts() {
    let db = StateDb::open_in_memory().unwrap();
    let id = db.ensure_domain("Python", "{\"用途\":\"系统入门\"}").unwrap();
    assert!(id.starts_with("dom_"));
}

#[test]
fn writes_all_tables_including_previously_empty_five() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python", "{}").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    assert_eq!(g.node_count, 3);
    assert_eq!(g.edge_count, 1);
    assert_eq!(g.source_count, 1);
    assert_eq!(g.link_count, 1);
    assert_eq!(g.term_count, 2);
    assert_eq!(g.prereq_count, 1);
    assert_eq!(g.path_entry_count, 1);

    db.record_signal(&dom, "check_error", Some("结构"), "示例信号", Some("42"))
        .unwrap();
    assert!(db.record_signal(&dom, "非法类型", None, "x", None).is_err());

    let o = db.overview(&dom).unwrap();
    assert_eq!(o.domain, 1);
    assert_eq!(o.source, 1);
    assert_eq!(o.node_source, 1);
    assert_eq!(o.term_prereq, 1);
    assert_eq!(o.path_entry, 1);
    assert_eq!(o.behavior_signal, 1);
    assert_eq!(o.path_state, 1);
    assert_eq!(db.list_sources(&dom).unwrap().len(), 1);
    assert_eq!(db.list_nodes(&dom).unwrap().len(), 3);
    assert_eq!(db.list_signals(&dom).unwrap().len(), 1);
}

#[test]
fn card_distribution_groups_by_reason() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python", "{}").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    assert_eq!(db.flush_cards(&dom, &sample_cards(), &g.label_ids).unwrap(), 2);

    let dist = db.card_distribution(&dom, "reason").unwrap();
    assert_eq!(dist.len(), 1);
    assert_eq!(dist[0].key, "新概念");
    assert_eq!(dist[0].count, 2);
    // 列名走白名单，注入形状一律拒绝
    assert!(db.card_distribution(&dom, "concept; DROP TABLE card").is_err());
}

#[test]
fn reopen_existing_db_is_idempotent() {
    let dir = std::env::temp_dir().join(format!("ariadne-reopen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python", "{}").unwrap();
    }
    let db = StateDb::open(&path).unwrap();
    assert!(db.latest_domain_id().unwrap().is_some());
    assert!(db.find_domain_id("Python").unwrap().is_some());
    assert!(db.find_domain_id("Rust").unwrap().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn snapshot_covers_every_read_section() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python", "{\"用途\":\"系统入门\"}").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    db.flush_cards(&dom, &sample_cards(), &g.label_ids).unwrap();

    let snap = db.snapshot(&dom).unwrap();
    assert_eq!(snap.domain_name.as_deref(), Some("Python"));
    assert_eq!(snap.overview.node, 3);
    assert_eq!(snap.nodes.len(), 3);
    assert_eq!(snap.sources.len(), 1);
    assert_eq!(snap.terms.len(), 2);
    assert_eq!(snap.cards.len(), 2);
    assert_eq!(snap.cards_by_reason.len(), 1);
    assert_eq!(snap.path_entries.len(), 1);

    // 领域解析：按名 / 取最新
    assert_eq!(
        db.resolve_domain_id(Some("Python")).unwrap().as_deref(),
        Some(dom.as_str())
    );
    assert_eq!(db.resolve_domain_id(None).unwrap().as_deref(), Some(dom.as_str()));
    let domains = db.list_domains().unwrap();
    assert_eq!(domains.len(), 1);
    assert_eq!(domains[0].name, "Python");
}

/// 卡片依据等级：锚点已挂来源的最高档 > 节点依据等级映射 > 无锚点兜底推断。
#[test]
fn card_grade_follows_anchor_sources_then_evidence() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python", "{}").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    // 「语言基础」挂了目录级来源 S1 → 目录级
    // 「标准库」无来源、依据等级 仅联网源 → 参考
    // 「不存在的节点」解析不到 → 兜底 推断，且 anchor 留 NULL
    let cards = vec![
        card("装饰器", "语言基础", 1),
        card("collections", "标准库", 2),
        card("野卡", "不存在的节点", 3),
    ];
    db.flush_cards(&dom, &cards, &g.label_ids).unwrap();

    let list = db.list_cards(&dom).unwrap();
    let grade_of = |concept: &str| {
        list.iter()
            .find(|c| c.concept == concept)
            .unwrap()
            .source_grade
            .clone()
    };
    assert_eq!(grade_of("装饰器"), "目录级");
    assert_eq!(grade_of("collections"), "参考");
    assert_eq!(grade_of("野卡"), "推断");
    assert!(list
        .iter()
        .find(|c| c.concept == "野卡")
        .unwrap()
        .anchor_node_id
        .is_none());
}

/// 术语出处落 `term.source_id`。
#[test]
fn term_source_lands() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python", "{}").unwrap();
    db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    let terms = db.list_terms(&dom).unwrap();
    let venv = terms.iter().find(|t| t.term == "venv").unwrap();
    assert!(venv.source_id.is_some(), "venv 应有出处");
    let pip = terms.iter().find(|t| t.term == "pip").unwrap();
    assert!(pip.source_id.is_none(), "pip 没写出处，应为 NULL");
}
