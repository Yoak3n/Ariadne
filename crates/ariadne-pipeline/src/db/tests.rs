//! 学习状态库的关键路径单测：11 表写入、幂等重开、分布与聚合快照。

use super::*;
use crate::graph::GraphSpec;
use crate::store::CardRecord;

#[test]
fn schema_applies_and_domain_inserts() {
    let db = StateDb::open_in_memory().unwrap();
    let id = db.ensure_domain("Python", "{\"用途\":\"系统入门\"}").unwrap();
    assert!(id.starts_with("dom_"));
}

/// 含来源、术语前置、路径记录的完整形状。
fn sample_spec() -> GraphSpec {
    serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"Python 入门","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"语言基础","parent":"R","depth":2,"evidence":"锚定依据","sources":["S1"]},
             {"id":"B","label":"标准库","parent":"R","depth":2,"evidence":"仅联网源"}],
           "edges":[{"pre":"A","suc":"B"}],
           "terms":[{"term":"venv","familiarity":"没见过","node":"A","source":"S1"},
                    {"term":"pip","familiarity":"没见过","node":"A","prereqs":["venv"]}],
           "path":["A"],
           "sources":[{"id":"S1","title":"官方 Tutorial","url":"https://docs.python.org/3/tutorial/",
                       "grade":"目录级","fingerprint":"toc-v1"}],
           "path_entries":[{"kind":"pending","node":"B","note":"标准库待展开"}]}"#,
    )
    .unwrap()
}

fn sample_cards() -> Vec<CardRecord> {
    vec![
        CardRecord {
            concept: "装饰器".into(),
            one_line: "给函数套壳".into(),
            anchor_node: "语言基础".into(),
            origin: "初始生成".into(),
            reason: "新概念".into(),
            creator_role: "gen".into(),
            creator_turn: 1,
        },
        CardRecord {
            concept: "推导式".into(),
            one_line: "一行造列表".into(),
            anchor_node: "语言基础".into(),
            origin: "初始生成".into(),
            reason: "新概念".into(),
            creator_role: "gen".into(),
            creator_turn: 2,
        },
    ]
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
    assert_eq!(snap.cards.len(), 2);
    assert_eq!(snap.cards_by_reason.len(), 1);

    // 领域解析：按名 / 取最新
    assert_eq!(db.resolve_domain_id(Some("Python")).unwrap().as_deref(), Some(dom.as_str()));
    assert_eq!(db.resolve_domain_id(None).unwrap().as_deref(), Some(dom.as_str()));
    let domains = db.list_domains().unwrap();
    assert_eq!(domains.len(), 1);
    assert_eq!(domains[0].name, "Python");
}

fn card(concept: &str, anchor: &str, turn: u32) -> CardRecord {
    CardRecord {
        concept: concept.into(),
        one_line: "一句话".into(),
        anchor_node: anchor.into(),
        origin: "初始生成".into(),
        reason: "新概念".into(),
        creator_role: "gen".into(),
        creator_turn: turn,
    }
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
    assert!(list.iter().find(|c| c.concept == "野卡").unwrap().anchor_node_id.is_none());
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

/// 运行期路径记录：增、列、解决；门槛拦住非法类型与跨领域节点。
#[test]
fn runtime_path_entries_are_gated_and_resolvable() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python", "{}").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    let node_row = g.label_ids.get("标准库").unwrap().clone();

    // 非法类型拒收
    assert!(db.add_path_entry(&dom, "乱写", None, "x").is_err());

    // 跨领域节点拒收
    let other = db.ensure_domain("Rust", "{}").unwrap();
    let foreign = db.insert_graph(&other, &sample_spec(), "gen").unwrap();
    let foreign_node = foreign.label_ids.get("标准库").unwrap().clone();
    assert!(db.add_path_entry(&dom, "pending", Some(&foreign_node), "串领域").is_err());

    // 正常新增 + 解决
    let id = db.add_path_entry(&dom, "pending", Some(&node_row), "标准库待展开").unwrap();
    let before = db.list_path_entries(&dom).unwrap();
    let entry = before.iter().find(|e| e.id == id).unwrap();
    assert_eq!(entry.kind, "pending");
    assert!(entry.resolved_at.is_none());

    assert!(db.resolve_path_entry(&id).unwrap());
    assert!(!db.resolve_path_entry(&id).unwrap(), "重复解决应返回 false");
    let after = db.list_path_entries(&dom).unwrap();
    assert!(after.iter().find(|e| e.id == id).unwrap().resolved_at.is_some());
}
