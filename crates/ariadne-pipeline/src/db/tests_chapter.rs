//! 分章规格（P3）的库侧测试：幂等 upsert、阅读序、JSON 数组往返。

use super::tests_fixture::sample_spec;
use super::write_spec::ChapterSpecInput;
use super::*;

/// 落一份样例图谱，返回 (域, 标签→行 id)。
fn seeded() -> (StateDb, String, std::collections::HashMap<String, String>) {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("规格域").unwrap();
    let inserted = db
        .insert_graph_with_fetch(&domain_id, &sample_spec(), "gen", &[])
        .unwrap();
    (db, domain_id, inserted.label_ids)
}

fn spec(node_id: &str, role: &str, order: i64) -> ChapterSpecInput {
    ChapterSpecInput {
        node_id: node_id.to_string(),
        role: role.to_string(),
        order_index: order,
        objectives: vec!["能说清 X".to_string()],
        scope_in: vec!["X 的定义".to_string()],
        scope_out: vec!["X 的实现细节".to_string()],
        prereqs: vec![],
        terms: vec!["venv".to_string()],
        evidence_ids: vec!["src_1".to_string()],
        length_budget: Some("约 800 字".to_string()),
        acceptance: vec!["能复述 X".to_string()],
        status: "ready".to_string(),
    }
}

/// 幂等：同一 (domain, node) 重交即更新，不产生重复行。
#[test]
fn upsert_is_idempotent_and_updates() {
    let (db, domain_id, labels) = seeded();
    let root = row_of_id(&labels, "Python 入门");
    db.upsert_chapter_spec(&domain_id, &spec(&root, "章", 0))
        .unwrap();

    let mut updated = spec(&root, "章", 0);
    updated.objectives = vec!["能说清 X".to_string(), "能画出 Y".to_string()];
    updated.length_budget = None;
    db.upsert_chapter_spec(&domain_id, &updated).unwrap();

    let rows = db.list_chapter_specs(&domain_id).unwrap();
    assert_eq!(rows.len(), 1, "幂等重交不产生重复行");
    assert_eq!(rows[0].objectives.len(), 2);
    assert_eq!(rows[0].length_budget, None);
    assert_eq!(rows[0].scope_out, vec!["X 的实现细节"]);
}

/// 阅读序：按 order_index 排序（乱序写入也按序读出）。
#[test]
fn specs_read_back_in_reading_order() {
    let (db, domain_id, labels) = seeded();
    let root = row_of_id(&labels, "Python 入门");
    let stdlib = row_of_id(&labels, "标准库");
    db.upsert_chapter_spec(&domain_id, &spec(&stdlib, "节", 1))
        .unwrap();
    db.upsert_chapter_spec(&domain_id, &spec(&root, "章", 0))
        .unwrap();

    let rows = db.list_chapter_specs(&domain_id).unwrap();
    assert_eq!(rows[0].node_id, root);
    assert_eq!(rows[1].node_id, stdlib);
    assert_eq!(rows[1].role, "节");
}

/// 指向不存在节点的规格拒写（FK 在库层兜底）。
#[test]
fn spec_requires_existing_node() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("空域").unwrap();
    let result = db.upsert_chapter_spec(&domain_id, &spec("nod_不存在", "章", 0));
    assert!(result.is_err(), "外键应挡住悬空的 node_id");
}

/// 学习入口的门槛：按 (domain, node) 判断有没有规格，别的领域不算。
#[test]
fn has_chapter_spec_tracks_the_node() {
    let (db, domain_id, labels) = seeded();
    let root = row_of_id(&labels, "Python 入门");
    assert!(!db.has_chapter_spec(&domain_id, &root).unwrap());
    db.upsert_chapter_spec(&domain_id, &spec(&root, "章", 0))
        .unwrap();
    assert!(db.has_chapter_spec(&domain_id, &root).unwrap());
    assert!(
        !db.has_chapter_spec("dom_别处", &root).unwrap(),
        "别的领域不能借到这条规格"
    );
}

fn row_of_id(labels: &std::collections::HashMap<String, String>, label: &str) -> String {
    labels.get(label).expect("标签应已落库").clone()
}
