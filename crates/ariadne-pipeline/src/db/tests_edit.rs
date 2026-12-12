//! 编辑与处置的关键路径单测：路径记录门槛、节点轻编辑（防环 / 深度预算 / 防孤儿）、
//! 卡片处置（改 / 疑问 / 撤下 / 恢复）。
//!
//! 写入与读侧见 [`super::tests`]；夹具见 [`super::tests_fixture`]。

use super::tests_fixture::{card, row_of, sample_spec, tree_spec};
use super::*;

/// 运行期路径记录：增、列、解决；门槛拦住非法类型与跨领域节点。
#[test]
fn runtime_path_entries_are_gated_and_resolvable() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    let node_row = g.label_ids.get("标准库").unwrap().clone();

    // 非法类型拒收
    assert!(db.add_path_entry(&dom, "乱写", None, "x").is_err());

    // 跨领域节点拒收
    let other = db.ensure_domain("Rust").unwrap();
    let foreign = db.insert_graph(&other, &sample_spec(), "gen").unwrap();
    let foreign_node = foreign.label_ids.get("标准库").unwrap().clone();
    assert!(db
        .add_path_entry(&dom, "pending", Some(&foreign_node), "串领域")
        .is_err());

    // 正常新增 + 解决
    let id = db
        .add_path_entry(&dom, "pending", Some(&node_row), "标准库待展开")
        .unwrap();
    let entry = db
        .list_path_entries(&dom)
        .unwrap()
        .into_iter()
        .find(|e| e.id == id)
        .unwrap();
    assert_eq!(entry.kind, "pending");
    assert!(entry.resolved_at.is_none());

    assert!(db.resolve_path_entry(&id).unwrap());
    assert!(!db.resolve_path_entry(&id).unwrap(), "重复解决应返回 false");
    let after = db.list_path_entries(&dom).unwrap();
    assert!(after
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .resolved_at
        .is_some());
}

/// 节点轻编辑：重命名 / 生命周期 / 改挂载（防环 + 深度预算）/ 撤下（防孤儿）/ 恢复。
#[test]
fn node_edits_are_gated() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &tree_spec(), "gen").unwrap();
    let (a, a1, b, b1) = (
        row_of(&g, "甲"),
        row_of(&g, "甲一"),
        row_of(&g, "乙"),
        row_of(&g, "乙一"),
    );

    // 重命名
    db.rename_node(&a, "甲改名").unwrap();
    assert!(db.rename_node(&a, "   ").is_err(), "空名应拒");
    assert!(db
        .list_nodes(&dom)
        .unwrap()
        .iter()
        .any(|n| n.label == "甲改名"));

    // 生命周期词表
    db.set_node_lifecycle(&a, "学习中").unwrap();
    assert!(db.set_node_lifecycle(&a, "乱写").is_err());

    // 改挂载：成环两条路都拒
    assert!(db.reparent_node(&a, Some(&a1)).is_err(), "挂到后代应拒");
    assert!(db.reparent_node(&a, Some(&a)).is_err(), "挂到自己应拒");

    // 改挂载：甲含甲一，挂到乙下 → 甲=3、甲一=4，仍在 5 层上限内
    db.reparent_node(&a, Some(&b)).unwrap();
    let nodes = db.list_nodes(&dom).unwrap();
    assert_eq!(nodes.iter().find(|n| n.id == a).unwrap().depth, 3);
    assert_eq!(nodes.iter().find(|n| n.id == a1).unwrap().depth, 4);

    // 再挂到乙一（depth 3）下 → 甲=4、甲一=5，正好落在 5 层上限内
    db.reparent_node(&a, Some(&b1)).unwrap();
    let nodes = db.list_nodes(&dom).unwrap();
    assert_eq!(nodes.iter().find(|n| n.id == a).unwrap().depth, 4);
    assert_eq!(nodes.iter().find(|n| n.id == a1).unwrap().depth, 5);
    // 挂回乙，后面按「甲=3」继续断言
    db.reparent_node(&a, Some(&b)).unwrap();

    // 撤下：有子节点拒绝（此时甲一仍挂在甲下）
    let err = db.retire_node(&a, "不想要了").unwrap_err();
    assert!(err.contains("子节点"), "{err}");

    // 改挂载：合法移动 + 深度重算（甲一提到根 → 深度 1，甲仍在乙下 = 3）
    db.reparent_node(&a1, None).unwrap();
    let nodes = db.list_nodes(&dom).unwrap();
    assert_eq!(nodes.iter().find(|n| n.id == a1).unwrap().depth, 1);
    assert_eq!(nodes.iter().find(|n| n.id == a).unwrap().depth, 3);

    // 现在甲是空壳，可以撤下
    db.retire_node(&a, "空壳了").unwrap();
    assert_eq!(db.list_nodes(&dom).unwrap().len(), 4);
    let trash = db.trash(&dom).unwrap();
    assert_eq!(trash.nodes.len(), 1);
    assert_eq!(trash.nodes[0].retire_reason.as_deref(), Some("空壳了"));

    assert!(db.restore_node(&a).unwrap());
    assert!(!db.restore_node(&a).unwrap(), "重复恢复应 false");
    assert_eq!(db.list_nodes(&dom).unwrap().len(), 5);
}

/// 手排顺序：同级上移/下移只动兄弟、边界不动、新节点落到同级末尾。
#[test]
fn sibling_reorder_is_manual_and_persistent() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &tree_spec(), "gen").unwrap();
    let (a, b) = (row_of(&g, "甲"), row_of(&g, "乙"));

    // 初始：生成顺序 根 → 甲 → 乙 → 甲一 → 乙一（同父兄弟序 = 甲在乙前）
    let labels = |db: &StateDb| -> Vec<String> {
        db.list_nodes(&dom)
            .unwrap()
            .into_iter()
            .map(|n| n.label)
            .collect()
    };
    assert_eq!(labels(&db), vec!["根", "甲", "乙", "甲一", "乙一"]);

    // 乙上移 → 换成 乙 在甲前。
    // 注意后两个**不动**：手排是"整棵树按当前顺序实体化再交换两个值"，
    // 而当前顺序是写侧的落库顺序（按深度分带：先根、再二层、再三层），
    // 所以甲一/乙一留在原位——它们本来就分属不同的父，彼此没有先后关系。
    assert!(db.move_sibling(&b, "up").unwrap());
    assert_eq!(labels(&db), vec!["根", "乙", "甲", "甲一", "乙一"]);

    // 已经到顶再上移：不报错，返回 false（界面按钮本来就该禁用）
    assert!(!db.move_sibling(&b, "up").unwrap());
    // 甲已经在末尾，下移也动不了
    assert!(!db.move_sibling(&a, "down").unwrap());

    // 甲上移换回原顺序
    assert!(db.move_sibling(&a, "up").unwrap());
    assert_eq!(labels(&db), vec!["根", "甲", "乙", "甲一", "乙一"]);

    // 方向词表
    assert!(db.move_sibling(&a, "sideways").is_err());

    // 手排之后新落的节点（sort_index = NULL）在同级里排到最后，不用每次插入都重排
    let spec: crate::graph::GraphSpec = serde_json::from_str(
        r#"{"nodes":[{"id":"New","label":"丙","parent":"R","depth":2,"evidence":"属推断待验"}]}"#,
    )
    .unwrap();
    db.insert_graph(&dom, &spec, "gen").unwrap();
    let after = labels(&db);
    let root_children: Vec<&String> = after
        .iter()
        .filter(|l| ["甲", "乙", "丙"].contains(&l.as_str()))
        .collect();
    assert_eq!(
        root_children,
        vec!["甲", "乙", "丙"],
        "新手排过的节点要落在同级末尾"
    );
}

/// 拖拽落位：把节点挪到任意兄弟前面（不是只能挪一格）、挪到末尾、跨父拒绝。
#[test]
fn sibling_drag_reorder_lands_anywhere_among_siblings() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &tree_spec(), "gen").unwrap();
    let (a, a1, b) = (row_of(&g, "甲"), row_of(&g, "甲一"), row_of(&g, "乙"));

    let labels = |db: &StateDb| -> Vec<String> {
        db.list_nodes(&dom)
            .unwrap()
            .into_iter()
            .map(|n| n.label)
            .collect()
    };
    assert_eq!(labels(&db), vec!["根", "甲", "乙", "甲一", "乙一"]);

    // 乙拖到甲前（落点在目标上方）→ 等价于一次上移
    assert!(db.move_sibling_before(&b, Some(&a)).unwrap());
    assert_eq!(labels(&db), vec!["根", "乙", "甲", "甲一", "乙一"]);

    // 乙拖到同级末尾（落点在最后一张卡片下方 → before = None）→ 回家
    assert!(db.move_sibling_before(&b, None).unwrap());
    assert_eq!(labels(&db), vec!["根", "甲", "乙", "甲一", "乙一"]);

    // 落点就是当前位置 / 落到自己身上：不算动，也不报错
    assert!(!db.move_sibling_before(&a, Some(&b)).unwrap());
    assert!(!db.move_sibling_before(&a, Some(&a)).unwrap());

    // 跨父落点（甲一是甲的孩子，不是乙的兄弟）→ 报错，且顺序原封不动
    let err = db.move_sibling_before(&b, Some(&a1)).unwrap_err();
    assert!(err.contains("兄弟"), "{err}");
    assert_eq!(labels(&db), vec!["根", "甲", "乙", "甲一", "乙一"]);
}

/// 卡片处置：改一句话 / 疑问标记 / 撤下（可恢复）/ 撤下后不可再改。
#[test]
fn card_disposal_round_trip() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    db.flush_cards(&dom, &[card("装饰器", "语言基础", 1)], &g.label_ids)
        .unwrap();

    let id = db.list_cards(&dom).unwrap()[0].id.clone();

    db.update_card_one_line(&id, "改过的一句话").unwrap();
    assert!(db.update_card_one_line(&id, "  ").is_err(), "空表述应拒");

    db.set_card_doubt(&id, true).unwrap();
    assert_eq!(db.list_cards(&dom).unwrap()[0].doubt_flag, 1);

    db.retire_card(&id, "过时了").unwrap();
    assert!(db.list_cards(&dom).unwrap().is_empty());
    let trash = db.trash(&dom).unwrap();
    assert_eq!(trash.cards.len(), 1);
    assert_eq!(trash.cards[0].retire_reason.as_deref(), Some("过时了"));

    // 已撤下的卡不能再改、不能重复撤
    assert!(db.update_card_one_line(&id, "x").is_err());
    assert!(db.retire_card(&id, "再撤").is_err());

    assert!(db.restore_card(&id).unwrap());
    assert!(!db.restore_card(&id).unwrap(), "重复恢复应 false");
    let back = db.list_cards(&dom).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].one_line, "改过的一句话");
}

/// 术语随聊更新（设计 5.7）：登记新词 / 升级等级 / 解释只增不抹 / 两道门槛。
#[test]
fn runtime_term_upsert_is_gated_and_keeps_definition() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.insert_graph(&dom, &sample_spec(), "gen").unwrap();

    // 门槛：等级必须在词表内；术语名不能空
    assert!(db.upsert_term(&dom, "装饰器", "乱写", None).is_err());
    assert!(db.upsert_term(&dom, "   ", "见过", None).is_err());

    // 登记图上没有的新词：created = true
    let fresh = db
        .upsert_term(&dom, "装饰器", "没见过", Some("定义期把函数换成返回值"))
        .unwrap();
    assert!(fresh.created);
    assert_eq!(fresh.previous, None);
    assert_eq!(fresh.familiarity, "没见过");

    // 升级图上已有的词：created = false，带出旧等级
    let up = db.upsert_term(&dom, "venv", "查过", None).unwrap();
    assert!(!up.created);
    assert_eq!(up.previous.as_deref(), Some("没见过"));

    // 不带解释的更新不抹掉已有解释
    let kept = db.upsert_term(&dom, "装饰器", "见过", None).unwrap();
    assert_eq!(kept.previous.as_deref(), Some("没见过"));
    let terms = db.list_terms(&dom).unwrap();
    let deco = terms.iter().find(|t| t.term == "装饰器").unwrap();
    assert_eq!(deco.familiarity, "见过");
    assert_eq!(deco.definition.as_deref(), Some("定义期把函数换成返回值"));

    // 带解释则覆盖
    db.upsert_term(&dom, "装饰器", "查过", Some("换掉函数的语法糖"))
        .unwrap();
    let terms = db.list_terms(&dom).unwrap();
    let deco = terms.iter().find(|t| t.term == "装饰器").unwrap();
    assert_eq!(deco.familiarity, "查过");
    assert_eq!(deco.definition.as_deref(), Some("换掉函数的语法糖"));
    assert_eq!(
        terms.iter().filter(|t| t.term == "装饰器").count(),
        1,
        "同一领域不重复登记"
    );
}

/// 撤下节点：关联边随它退役、`current_node_id` 清空；恢复时边回来、位置不回填。
#[test]
fn retiring_a_node_retires_its_edges_and_clears_current_node() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &sample_spec(), "gen").unwrap();
    let a = g.label_ids.get("语言基础").unwrap().clone();

    assert_eq!(db.list_edges(&dom).unwrap().len(), 1);
    assert_eq!(
        db.current_node_id(&dom).unwrap().as_deref(),
        Some(a.as_str())
    );

    db.retire_node(&a, "用户撤下").unwrap();
    assert!(
        db.list_edges(&dom).unwrap().is_empty(),
        "边随节点退役（读侧本就按 edge.retired_at 过滤）"
    );
    assert_eq!(
        db.current_node_id(&dom).unwrap(),
        None,
        "当前位置不能落在看不见的节点上"
    );

    assert!(db.restore_node(&a).unwrap());
    assert_eq!(
        db.list_edges(&dom).unwrap().len(),
        1,
        "随它撤下的边要一起回来"
    );
    assert_eq!(
        db.current_node_id(&dom).unwrap(),
        None,
        "位置不回填（不替用户猜）"
    );
}

/// 手搭节点：父/深度/重名/证据门槛，以及插到兄弟前面的顺序。
#[test]
fn add_node_is_gated_and_orders_before_sibling() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &tree_spec(), "gen").unwrap();
    let (root, a1, b) = (row_of(&g, "根"), row_of(&g, "甲一"), row_of(&g, "乙"));

    let id = db
        .add_node(&dom, "新增", Some(&root), "属推断待验", Some(&b))
        .unwrap();
    assert_eq!(
        db.list_nodes(&dom)
            .unwrap()
            .iter()
            .find(|node| node.id == id)
            .unwrap()
            .depth,
        2
    );
    let nodes = db.list_nodes(&dom).unwrap();
    let siblings: Vec<&str> = nodes
        .iter()
        .filter(|node| node.parent_id.as_deref() == Some(root.as_str()))
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(siblings, ["甲", "新增", "乙"], "新节点应插在乙前面");

    assert!(
        db.add_node(&dom, "  ", Some(&root), "属推断待验", None)
            .is_err(),
        "空名应拒"
    );
    assert!(
        db.add_node(&dom, "甲", Some(&root), "属推断待验", None)
            .is_err(),
        "重名应拒"
    );
    assert!(
        db.add_node(&dom, "乱写", Some(&root), "乱写", None)
            .is_err(),
        "证据词表应拒"
    );

    let deep = db
        .add_node(&dom, "第四层", Some(&a1), "属推断待验", None)
        .unwrap();
    let deeper = db
        .add_node(&dom, "第五层", Some(&deep), "属推断待验", None)
        .unwrap();
    assert!(
        db.add_node(&dom, "第六层", Some(&deeper), "属推断待验", None)
            .is_err(),
        "超过 5 层应拒"
    );
}

/// 拖拽落位：改挂载 + 排位在一个事务里；跨父不会留下半截。
#[test]
fn move_node_reparents_and_places_in_one_transaction() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let g = db.insert_graph(&dom, &tree_spec(), "gen").unwrap();
    let (a1, b, b1) = (row_of(&g, "甲一"), row_of(&g, "乙"), row_of(&g, "乙一"));

    db.move_node(&a1, &b, Some(&b1)).unwrap();
    let nodes = db.list_nodes(&dom).unwrap();
    let moved = nodes.iter().find(|node| node.id == a1).unwrap();
    assert_eq!(moved.parent_id.as_deref(), Some(b.as_str()));
    assert_eq!(moved.depth, 3);
    let siblings: Vec<&str> = nodes
        .iter()
        .filter(|node| node.parent_id.as_deref() == Some(b.as_str()))
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(siblings, ["甲一", "乙一"]);

    // 成环仍然要拒：把乙拖到自己的后代甲一下面。
    assert!(db.move_node(&b, &a1, None).is_err());
}
