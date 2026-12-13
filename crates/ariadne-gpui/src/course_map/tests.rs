use ariadne_pipeline::db::EdgeRow;

use super::*;

fn node(id: &str, label: &str, parent: Option<&str>, depth: i64) -> NodeRow {
    NodeRow {
        id: id.into(),
        label: label.into(),
        parent_id: parent.map(str::to_string),
        depth,
        scope: "全景".into(),
        lifecycle: "待补".into(),
        evidence_grade: "锚定依据".into(),
    }
}

fn edge(pre: &str, suc: &str) -> EdgeRow {
    edge_kind(pre, suc, "prereq", None)
}

fn edge_kind(pre: &str, suc: &str, kind: &str, note: Option<&str>) -> EdgeRow {
    EdgeRow {
        id: format!("e-{pre}-{suc}-{kind}"),
        pre_id: pre.into(),
        suc_id: suc.into(),
        kind: kind.into(),
        note: note.map(str::to_string),
    }
}

fn build(nodes: &[NodeRow], edges: &[EdgeRow], current: Option<&str>) -> CourseMap {
    CourseMap::build(nodes, edges, current)
}

/// r → c1 → s1 → i1
///        → s2
///   → c2
fn sample() -> Vec<NodeRow> {
    vec![
        node("r", "课程", None, 1),
        node("c1", "章一", Some("r"), 2),
        node("s1", "节一", Some("c1"), 3),
        node("i1", "条目一", Some("s1"), 4),
        node("s2", "节二", Some("c1"), 3),
        node("c2", "章二", Some("r"), 2),
    ]
}

#[test]
fn groups_chapters_sections_items_in_reading_order() {
    let map = build(&sample(), &[], None);
    assert_eq!(map.chapters.len(), 2);
    assert_eq!(map.chapters[0].label, "章一");
    assert_eq!(map.chapters[1].label, "章二");
    assert_eq!(map.chapters[0].order, 1);
    assert_eq!(map.chapters[1].order, 2);

    let chapter = &map.chapters[0];
    assert_eq!(chapter.section_count(), 2);
    assert_eq!(chapter.sections[0].label, "节一");
    assert_eq!(chapter.sections[1].label, "节二");
    assert_eq!(chapter.sections[0].items.len(), 1);
    assert_eq!(chapter.sections[0].items[0].label, "条目一");
    assert_eq!(chapter.sections[0].items[0].depth, 4);
}

#[test]
fn current_flags_follow_current_node() {
    let map = build(&sample(), &[], Some("s2"));
    assert!(map.chapters[0].current);
    assert!(!map.chapters[1].current);
    assert!(!map.chapters[0].sections[0].current);
    assert!(map.chapters[0].sections[1].current);
    assert_eq!(map.current_id(), Some("s2"));
}

#[test]
fn current_id_is_none_without_a_current_node() {
    let map = build(&sample(), &[], None);
    assert_eq!(map.current_id(), None);
}

#[test]
fn previous_sibling_prereq_is_implicit() {
    let mut nodes = sample();
    nodes.insert(5, node("s3", "节三", Some("c1"), 3));
    let map = build(
        &nodes,
        &[edge("s1", "s2"), edge("s2", "s3"), edge("s1", "s3")],
        None,
    );
    let sections = &map.chapters[0].sections;
    assert!(sections[1].prereqs.is_empty());
    let s3: Vec<&str> = sections[2].prereqs.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(s3, vec!["s1"]);
}

#[test]
fn cross_chapter_prereq_keeps_chapter_name() {
    let mut nodes = sample();
    nodes.insert(5, node("s3", "跨章节", Some("c2"), 3));
    let map = build(&nodes, &[edge("s1", "s3")], None);
    let s3 = &map.chapters[1].sections[0];
    assert_eq!(s3.prereqs.len(), 1);
    assert!(s3.prereqs[0].external);
    assert_eq!(s3.prereqs[0].chapter_order, Some(1));
    assert!(s3.prereqs[0].display().contains("第 1 章"));
    assert_eq!(map.chapters[1].cross_from, vec![1]);
}

#[test]
fn chapter_node_prereq_is_skipped_for_own_sections() {
    let map = build(&sample(), &[edge("c1", "s1")], None);
    assert!(map.chapters[0].sections[0].prereqs.is_empty());
}

#[test]
fn counts_include_items_and_hide_zero_statuses() {
    let mut nodes = sample();
    nodes[2].lifecycle = "学习中".into();
    nodes[3].lifecycle = "待补".into();
    nodes[4].lifecycle = "已检查".into();
    let map = build(&nodes, &[], None);
    let counts = map.chapters[0].counts;
    assert_eq!(counts.learning, 1);
    assert_eq!(counts.pending, 1);
    assert_eq!(counts.checked, 1);
    assert_eq!(counts.solid, 0);
    assert_eq!(
        counts.hint().as_deref(),
        Some("1 学习中 · 1 待补 · 1 已检查")
    );
}

#[test]
fn locate_builds_chapter_section_item_paths() {
    let map = build(&sample(), &[], None);
    assert_eq!(map.locate("r"), Some("课程"));
    assert_eq!(map.locate("c1"), Some("第 1 章 · 章一"));
    assert_eq!(map.locate("s1"), Some("第 1 章 · 章一 / 节一"));
    assert_eq!(map.locate("i1"), Some("第 1 章 · 章一 / 节一 / 条目一"));
    assert_eq!(map.locate("nope"), None);
}

#[test]
fn subtree_ids_include_descendants() {
    let map = build(&sample(), &[], None);
    let chapter = map.subtree_ids("c1");
    for id in ["c1", "s1", "i1", "s2"] {
        assert!(
            chapter.contains(&id.to_string()),
            "{id} missing in {chapter:?}"
        );
    }
    let section = map.subtree_ids("s1");
    assert!(section.contains(&"i1".to_string()));
    assert!(!section.contains(&"s2".to_string()));
}

#[test]
fn multiple_roots_fall_back_to_root_chapters() {
    let nodes = vec![
        node("a", "根甲", None, 1),
        node("a1", "甲节", Some("a"), 2),
        node("b", "根乙", None, 1),
        node("b1", "乙节", Some("b"), 2),
    ];
    let map = build(&nodes, &[], None);
    assert_eq!(map.chapters.len(), 2);
    assert_eq!(map.chapters[0].label, "根甲");
    assert_eq!(map.chapters[0].sections[0].label, "甲节");
    assert_eq!(map.chapters[1].label, "根乙");
}

#[test]
fn missing_parent_becomes_a_chapter_without_panicking() {
    let nodes = vec![
        node("r", "课程", None, 1),
        node("c1", "章一", Some("r"), 2),
        node("x", "孤儿", Some("gone"), 3),
    ];
    let map = build(&nodes, &[], None);
    assert_eq!(map.chapters.len(), 2);
    assert!(map.chapters.iter().any(|c| c.label == "孤儿"));
}

#[test]
fn chapter_of_finds_the_owning_chapter() {
    let map = build(&sample(), &[], None);
    assert_eq!(map.chapter_index_of("s1"), Some(0));
    assert_eq!(map.chapter_index_of("c2"), Some(1));
    assert_eq!(map.chapter_of("i1").map(|c| c.label.as_str()), Some("章一"));
    assert_eq!(map.chapter_index_of("r"), None);
}

#[test]
fn prereq_display_does_not_repeat_chapter_label() {
    let chapter = Link {
        id: "c1".into(),
        label: "章一".into(),
        chapter_order: Some(1),
        chapter_label: Some("章一".into()),
        external: true,
        note: None,
    };
    assert_eq!(chapter.display(), "第 1 章 · 章一");

    let section = Link {
        id: "s1".into(),
        label: "节一".into(),
        chapter_order: Some(1),
        chapter_label: Some("章一".into()),
        external: true,
        note: None,
    };
    assert_eq!(section.display(), "第 1 章 · 章一 / 节一");
}

#[test]
fn related_edges_appear_on_both_endpoints_and_carry_note() {
    let map = build(
        &sample(),
        &[edge_kind("s1", "s2", "related", Some("同章的两个侧面"))],
        None,
    );
    let section = &map.chapters[0].sections[0];
    assert!(section.prereqs.is_empty());
    assert_eq!(section.related.len(), 1);
    assert_eq!(section.related[0].label, "节二");
    assert_eq!(section.related[0].note.as_deref(), Some("同章的两个侧面"));

    let peer = &map.chapters[0].sections[1];
    assert_eq!(peer.related.len(), 1);
    assert_eq!(peer.related[0].label, "节一");
    assert_eq!(map.prereq_total, 0, "related 不计入前置数");
}

#[test]
fn chapter_related_is_rendered_on_overview() {
    let map = build(
        &sample(),
        &[edge_kind("c1", "c2", "related", Some("两章互参"))],
        None,
    );
    let first = &map.chapters[0];
    assert_eq!(first.related.len(), 1);
    assert_eq!(first.related[0].label, "章二");
    assert_eq!(first.related[0].display(), "第 2 章 · 章二");
    assert_eq!(map.chapters[1].related[0].label, "章一");
}

#[test]
fn duplicate_ids_are_ignored() {
    let mut nodes = sample();
    nodes.push(node("c1", "重复章", Some("r"), 2));
    let map = build(&nodes, &[], None);
    assert_eq!(map.chapters.len(), 2);
    assert_eq!(map.chapters[0].label, "章一");
    assert_eq!(map.chapters[0].sections.len(), 2);
}

#[test]
fn position_projects_current_breadcrumb_and_turn_chapters() {
    let mut nodes = sample();
    nodes.push(node("s3", "章二节", Some("c2"), 3));
    let map = build(&nodes, &[], Some("s1"));
    let turns = vec![
        TurnSection {
            turn: 1,
            node_id: "s1".into(),
        },
        TurnSection {
            turn: 2,
            node_id: "s2".into(),
        },
        // 深度 4 的条目也归它的节所在的章。
        TurnSection {
            turn: 3,
            node_id: "i1".into(),
        },
        TurnSection {
            turn: 4,
            node_id: "s3".into(),
        },
    ];
    let position = map.position(Some("s1"), &turns);
    assert_eq!(position.label.as_deref(), Some("第 1 章 · 章一 / 节一"));
    assert_eq!(position.chapters[&1].label, "第 1 章 · 章一");
    assert_eq!(position.chapters[&2].id, "c1");
    assert_eq!(position.chapters[&3].id, "c1");
    assert_eq!(position.chapters[&4].id, "c2");
    assert_eq!(position.chapters[&4].label, "第 2 章 · 章二");
}
