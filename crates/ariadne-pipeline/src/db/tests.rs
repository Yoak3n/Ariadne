//! 写入与读侧的关键路径单测：11 表写入、幂等重开、分布、快照、依据等级与术语出处。
//!
//! 编辑与处置见 [`super::tests_edit`]；夹具见 [`super::tests_fixture`]。

use super::tests_fixture::{card, sample_cards, sample_spec};
use super::*;

#[test]
fn schema_applies_and_domain_inserts() {
    let db = StateDb::open_in_memory().unwrap();
    let id = db.ensure_domain("Python").unwrap();
    assert!(id.starts_with("dom_"));
}

#[test]
fn writes_all_tables_including_previously_empty_five() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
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
fn node_order_follows_writer_not_alphabet() {
    // 排序是**教学顺序**的载体，读侧必须原样还回写侧的入库顺序。
    // 早先读侧是 `ORDER BY depth, label`（中文码点序），把顺序整个毁掉——
    // 实测一级分支变成「…语言核心…」落在中间，用户直接问「怎么在中间？」。
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.insert_graph(&dom, &super::tests_fixture::tree_spec(), "gen")
        .unwrap();

    let labels: Vec<String> = db
        .list_nodes(&dom)
        .unwrap()
        .into_iter()
        .map(|n| n.label)
        .collect();

    // 写侧 `order_nodes` 按深度升序落库（同深度保持源顺序，`sort_by_key` 是稳定排序），
    // 所以入库顺序 = 根 → 甲 → 乙 → 甲一 → 乙一。关键是**同一个父下的兄弟**保持源顺序：
    // 甲在乙前，甲一在乙一前。按标签排会得到 乙/乙一/根/甲/甲一（码点序），完全不同——
    // 这条断言就是防它被改回去的。
    assert_eq!(labels, vec!["根", "甲", "乙", "甲一", "乙一"]);
}

#[test]
fn next_node_follows_the_reading_order_and_restarts_from_the_first_section() {
    // 「下一节」推进用：阅读序里的**下一节**（根不是一节，跳过）；位置缺失/指不到 → 回到第一章。
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.insert_graph(&dom, &super::tests_fixture::tree_spec(), "gen")
        .unwrap();
    let ids: Vec<String> = db
        .list_nodes(&dom)
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    // 阅读序：根（depth 1）→ 甲 → 乙 → 甲一 → 乙一
    let (root, a, b, a1, b1) = (&ids[0], &ids[1], &ids[2], &ids[3], &ids[4]);

    assert_eq!(
        db.next_node_after(&dom, None).unwrap().unwrap().id,
        *a,
        "没有位置就从第一章起"
    );
    assert_eq!(
        db.next_node_after(&dom, Some(root.as_str()))
            .unwrap()
            .unwrap()
            .id,
        *a,
        "根不是一节：从它之后的第一章起"
    );
    assert_eq!(db.next_node_after(&dom, Some(a)).unwrap().unwrap().id, *b);
    assert_eq!(db.next_node_after(&dom, Some(a1)).unwrap().unwrap().id, *b1);
    assert_eq!(
        db.next_node_after(&dom, Some("nod_没这个"))
            .unwrap()
            .unwrap()
            .id,
        *a,
        "指不到就从头起步，不猜"
    );
    assert!(
        db.next_node_after(&dom, Some(b1)).unwrap().is_none(),
        "末端之后没有下一节"
    );
}

/// 生成期的起点：图谱建议的起点是根时不落位，位置落在第一章（根是领域挂载点，不是一节）。
#[test]
fn suggested_start_at_the_root_lands_on_the_first_section() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let mut spec = super::tests_fixture::tree_spec();
    spec.path = vec!["R".into()];
    let g = db.insert_graph(&dom, &spec, "gen").unwrap();

    let current = db.current_node_id(&dom).unwrap();
    assert_eq!(
        current.as_deref(),
        g.label_ids.get("甲").map(String::as_str),
        "建议起点是根 → 落在第一章"
    );
    assert_ne!(
        current.as_deref(),
        g.label_ids.get("根").map(String::as_str),
        "根不占课表一位"
    );
}

#[test]
fn card_distribution_groups_by_reason() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    let first = db.flush_cards(&dom, &sample_cards(), &g.label_ids).unwrap();
    assert_eq!(first.inserted, 2);

    let dist = db.card_distribution(&dom, "reason").unwrap();
    assert_eq!(dist.len(), 1);
    assert_eq!(dist[0].key, "新概念");
    assert_eq!(dist[0].count, 2);
    // 列名走白名单，注入形状一律拒绝
    assert!(db
        .card_distribution(&dom, "concept; DROP TABLE card")
        .is_err());
}

#[test]
fn reopen_existing_db_is_idempotent() {
    let dir = std::env::temp_dir().join(format!("ariadne-reopen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python").unwrap();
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
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    db.flush_cards(&dom, &sample_cards(), &g.label_ids).unwrap();

    let snap = db.snapshot(&dom).unwrap();
    assert_eq!(snap.domain_name.as_deref(), Some("Python"));
    assert_eq!(snap.overview.node, 3);
    assert_eq!(snap.nodes.len(), 3);
    assert_eq!(snap.edges.len(), 1, "画布连线要的边列表");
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
    assert_eq!(
        db.resolve_domain_id(None).unwrap().as_deref(),
        Some(dom.as_str())
    );
    let domains = db.list_domains().unwrap();
    assert_eq!(domains.len(), 1);
    assert_eq!(domains[0].name, "Python");
}

/// 卡片依据等级：锚点已挂来源的最高档 > 节点依据等级映射 > 无锚点兜底推断。
#[test]
fn card_grade_follows_anchor_sources_then_evidence() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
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

/// 术语出处落 `term.source_id`；生成期的一句话解释落 `term.definition`。
#[test]
fn term_source_and_definition_land() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    let terms = db.list_terms(&dom).unwrap();
    let venv = terms.iter().find(|t| t.term == "venv").unwrap();
    assert!(venv.source_id.is_some(), "venv 应有出处");
    assert_eq!(
        venv.definition.as_deref(),
        Some("每个项目一个独立包目录"),
        "生成期给的解释应落库（chip hover 靠它）"
    );
    let pip = terms.iter().find(|t| t.term == "pip").unwrap();
    assert!(pip.source_id.is_none(), "pip 没写出处，应为 NULL");
    assert!(
        pip.definition.is_none(),
        "pip 没写解释，应为 NULL（不拒没写）"
    );
}

/// 术语前置依赖随术语一起读出来，且带上前置自己的等级
/// （调用方要标「未接触的前置」，见设计 5.7 的解释边界）。
#[test]
fn term_prereqs_are_read_with_their_levels() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    let terms = db.list_terms(&dom).unwrap();
    let pip = terms.iter().find(|t| t.term == "pip").unwrap();
    assert_eq!(pip.prereqs.len(), 1);
    assert_eq!(pip.prereqs[0].term, "venv");
    assert_eq!(pip.prereqs[0].familiarity, "没见过");
    assert!(pip.prereqs[0].is_unmet());

    let venv = terms.iter().find(|t| t.term == "venv").unwrap();
    assert!(venv.prereqs.is_empty(), "venv 没有前置");
}

/// 老库（还没有 `term.definition` 列）打开时自动补列。
///
/// 回归点：`CREATE TABLE IF NOT EXISTS` 对已存在的表什么都不做，不补列的话
/// 老库一 `SELECT definition` 就炸——而 `runs/` 与用户数据目录里都是老库。
#[test]
fn opening_an_old_db_adds_the_definition_column() {
    let dir = std::env::temp_dir().join(format!("ariadne-migrate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python").unwrap();
        // 把新列摘掉，模拟「加列之前」的库
        db.conn
            .execute("ALTER TABLE term DROP COLUMN definition", [])
            .unwrap();
    }
    // 重开即补列
    let db = StateDb::open(&path).unwrap();
    let dom = db.find_domain_id("Python").unwrap().unwrap();
    db.upsert_term(&dom, "装饰器", "没见过", Some("定义期执行"))
        .unwrap();
    let terms = db.list_terms(&dom).unwrap();
    assert_eq!(terms[0].definition.as_deref(), Some("定义期执行"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 抓取台账：只有真抓过的来源才盖 `fetched_at` / `content_hash` / `snippet`。
#[test]
fn fetched_sources_get_fingerprint_columns_from_the_ledger() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let fetched = vec![ariadne_agent::domain::FetchRecord {
        requested: "https://docs.python.org/3/tutorial/".into(),
        url: "https://docs.python.org/3/tutorial/index.html".into(),
        title: "The Python Tutorial".into(),
        content_hash: "abc123".into(),
        snippet: "Python 官方教程目录".into(),
        chars: 42,
        truncated: false,
    }];
    let g = db
        .insert_graph_with_fetch(&dom, &sample_spec(), "gen", &fetched)
        .unwrap();
    assert_eq!(g.source_count, 1);
    assert_eq!(g.fetched_source_count, 1, "请求 URL 归一化后应命中台账");

    let sources = db.list_sources(&dom).unwrap();
    assert_eq!(sources[0].content_hash.as_deref(), Some("abc123"));
    assert_eq!(sources[0].snippet.as_deref(), Some("Python 官方教程目录"));
    assert!(sources[0].fetched_at.is_some(), "落库时盖章");
}

/// 没有台账时不报错、三列留空——导入外部图谱与「凭记忆写的来源」都走这条
/// （空**不是**拒收条件，但一眼分得清真抓过与否）。
#[test]
fn sources_without_ledger_keep_fingerprint_columns_empty() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    assert_eq!(g.fetched_source_count, 0);
    let sources = db.list_sources(&dom).unwrap();
    assert_eq!(sources[0].fetched_at, None);
    assert_eq!(sources[0].content_hash, None);
    assert_eq!(sources[0].snippet, None);
}

/// 同名 label（老库 / 导入路径可能有）：写侧 `label_ids` 与读侧 `label_ids()` 必须同一套语义
/// ——都取先到先得的那一行，否则卡片锚点在本轮与后续轮会挂到不同节点。
#[test]
fn duplicate_labels_resolve_the_same_on_both_sides() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let mut spec = sample_spec();
    // 故意造重名（校验器会拒；这里验的是 DB 层的兜底语义）
    spec.nodes[2].label = spec.nodes[1].label.clone();
    let g = db.insert_graph(&dom, &spec, "gen").unwrap();

    let write_side = g.label_ids.get("语言基础").unwrap().clone();
    let read_side = db.label_ids(&dom).unwrap().get("语言基础").unwrap().clone();
    assert_eq!(write_side, read_side, "写侧与读侧必须指向同一个节点行");
}

/// 图谱写入是一个事务：后段失败要整块回滚，不留「节点已落、边与术语缺」的半张图。
///
/// 造法：来源等级非法 → 撞 `source.grade` 的 CHECK（这一步在节点写入**之后**）。
#[test]
fn graph_write_rolls_back_when_a_later_step_fails() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let mut spec = sample_spec();
    spec.sources[0].grade = "传说级".to_string();

    assert!(
        db.insert_graph(&dom, &spec, "gen").is_err(),
        "非法等级应报错"
    );
    assert!(
        db.list_nodes(&dom).unwrap().is_empty(),
        "节点必须随事务回滚"
    );
    assert!(
        db.list_sources(&dom).unwrap().is_empty(),
        "来源必须随事务回滚"
    );
    assert!(db.list_edges(&dom).unwrap().is_empty(), "边必须随事务回滚");
}
