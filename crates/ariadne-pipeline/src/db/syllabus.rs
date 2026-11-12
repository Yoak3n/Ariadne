//! 课表：教学单位与顺序（纯函数，可直接单测）。
//!
//! 口径（2026-11-12 用户定）：**章是分组，课按节开**。
//! - 节 = depth 3，每个节单独一课；
//! - 章 = depth 2，有子节时只做分组、不单独开课；两层图谱（没有节）时章本身就是一课；
//! - 条目 = depth 4，并进所属节，不单独开课；
//! - 根 = depth 1，是领域挂载点，永远不是课。
//!
//! 顺序是**树前序**：章 → 它的第一节 → 下一节 → … → 下一章。
//! 不能用 [`super::read_graph::StateDb::list_nodes`] 的顺序当课表——那是写库顺序，
//! 生成期按深度广度优先落库（所有章先于所有节），照着讲会第一章没讲完就跳到第二章。

use std::collections::{HashMap, HashSet};

use super::NodeRow;

/// 这节课是不是「节」这一级（depth 3），或没有子节的章（depth 2）。
fn is_lesson(node: &NodeRow, has_children: bool) -> bool {
    node.depth == 3 || (node.depth == 2 && !has_children)
}

/// 这个节点本身是不是一课（depth 4 的条目并进所属节，不算课）。
pub fn is_lesson_node(nodes: &[NodeRow], node: &NodeRow) -> bool {
    let has_children = nodes
        .iter()
        .any(|n| n.parent_id.as_deref() == Some(node.id.as_str()));
    is_lesson(node, has_children)
}

/// 树前序（父 → 子；同级按 `nodes` 里的出现顺序，即读侧的生成/手排顺序）。
///
/// 同时返回「有子节点的父 id」集合：判断叶章要用它。
/// 环与断裂父链兜底追加到末尾，保证每个节点都走一遍。
fn preorder(nodes: &[NodeRow]) -> (Vec<&NodeRow>, HashSet<&str>) {
    let by_id: HashMap<&str, &NodeRow> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut children: HashMap<&str, Vec<&NodeRow>> = HashMap::new();
    let mut roots = Vec::new();
    for node in nodes {
        match node.parent_id.as_deref() {
            Some(parent) if parent != node.id.as_str() && by_id.contains_key(parent) => {
                children.entry(parent).or_default().push(node);
            }
            _ => roots.push(node),
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(nodes.len());
    let mut stack: Vec<&NodeRow> = roots.iter().rev().copied().collect();
    while let Some(node) = stack.pop() {
        if !seen.insert(node.id.as_str()) {
            continue;
        }
        out.push(node);
        if let Some(kids) = children.get(node.id.as_str()) {
            for kid in kids.iter().rev() {
                stack.push(kid);
            }
        }
    }
    for node in nodes {
        if seen.insert(node.id.as_str()) {
            out.push(node);
        }
    }
    (out, children.keys().copied().collect())
}

/// 课表里的全部课，按树前序。
pub fn lessons(nodes: &[NodeRow]) -> Vec<&NodeRow> {
    let (order, with_children) = preorder(nodes);
    order
        .into_iter()
        .filter(|node| is_lesson(node, with_children.contains(node.id.as_str())))
        .collect()
}

/// 从 `at` 开始讲：`at` 本身是一课就讲它；是条目就退回所属节；
/// 是根 / 有子节的章就从它的第一节课起；`None` / 指不到 → 第一节。
pub fn lesson_at_or_after<'a>(nodes: &'a [NodeRow], at: Option<&str>) -> Option<&'a NodeRow> {
    let (order, with_children) = preorder(nodes);
    let is_unit = |node: &&NodeRow| is_lesson(node, with_children.contains(node.id.as_str()));
    let first = || order.iter().find(|node| is_unit(node)).copied();

    let Some(at) = at else { return first() };
    let Some(index) = order.iter().position(|node| node.id == at) else {
        return first();
    };
    let node = order[index];
    if is_unit(&node) {
        return Some(node);
    }
    // 条目（depth > 3）并进所属节：向父链找最近的一课。
    if node.depth > 3 {
        if let Some(ancestor) = ancestor_lesson(nodes, node, &with_children) {
            return Some(ancestor);
        }
    }
    order[index..].iter().find(|node| is_unit(node)).copied()
}

/// 课表里的下一课。
///
/// - 当前位置是一课 / 条目 → 从它后面找（「下一节」不回头）；
/// - 当前位置是根 / 有子节的章 → 它自己的第一节就是下一课；
/// - `None` / 指不到 → 第一节（「下一节」永远有落点）。
pub fn next_lesson<'a>(nodes: &'a [NodeRow], current: Option<&str>) -> Option<&'a NodeRow> {
    let (order, with_children) = preorder(nodes);
    let is_unit = |node: &&NodeRow| is_lesson(node, with_children.contains(node.id.as_str()));
    let first = || order.iter().find(|node| is_unit(node)).copied();

    let Some(current) = current else {
        return first();
    };
    let Some(index) = order.iter().position(|node| node.id == current) else {
        return first();
    };
    let node = order[index];
    if is_unit(&node) || node.depth > 3 {
        return order[index + 1..]
            .iter()
            .find(|node| is_unit(node))
            .copied();
    }
    order[index..].iter().find(|node| is_unit(node)).copied()
}

/// 父链上最近的一课（条目 → 所属节 / 叶章）。
fn ancestor_lesson<'a>(
    nodes: &'a [NodeRow],
    node: &NodeRow,
    with_children: &HashSet<&str>,
) -> Option<&'a NodeRow> {
    let by_id: HashMap<&str, &NodeRow> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut cur = node.parent_id.as_deref();
    let mut guard = 0usize;
    while let Some(parent) = cur {
        guard += 1;
        if guard > nodes.len() {
            break;
        }
        let row = *by_id.get(parent)?;
        if is_lesson(row, with_children.contains(row.id.as_str())) {
            return Some(row);
        }
        cur = row.parent_id.as_deref();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, depth: i64, parent: Option<&str>) -> NodeRow {
        NodeRow {
            id: id.into(),
            label: id.into(),
            parent_id: parent.map(str::to_string),
            depth,
            scope: "全景".into(),
            lifecycle: "待补".into(),
            evidence_grade: "属推断待验".into(),
        }
    }

    /// R → A（章）→ A1（节）→ A1x（条目）
    ///              → A2（节）
    ///   → B（章）→ B1（节）
    ///   → C（没有子节的章）
    ///
    /// 写库顺序故意是「所有章先于所有节」，课表不能被它带偏。
    fn graph() -> Vec<NodeRow> {
        vec![
            node("R", 1, None),
            node("A", 2, Some("R")),
            node("B", 2, Some("R")),
            node("C", 2, Some("R")),
            node("A1", 3, Some("A")),
            node("A2", 3, Some("A")),
            node("A1x", 4, Some("A1")),
            node("B1", 3, Some("B")),
        ]
    }

    fn ids<'a>(rows: &'a [&'a NodeRow]) -> Vec<&'a str> {
        rows.iter().map(|n| n.id.as_str()).collect()
    }

    #[test]
    fn lessons_follow_tree_preorder_and_skip_group_chapters() {
        let nodes = graph();
        assert_eq!(ids(&lessons(&nodes)), vec!["A1", "A2", "B1", "C"]);
    }

    #[test]
    fn start_at_a_node_keeps_the_node_or_falls_into_its_section() {
        let nodes = graph();
        let at = |id: &str| lesson_at_or_after(&nodes, Some(id)).map(|node| node.id.as_str());
        // 章节本身就是课
        assert_eq!(at("A1"), Some("A1"));
        // 条目退回所属节
        assert_eq!(at("A1x"), Some("A1"));
        // 有子节的章 / 根 → 它的第一节
        assert_eq!(at("A"), Some("A1"));
        assert_eq!(at("R"), Some("A1"));
        // 叶章本身就是课
        assert_eq!(at("C"), Some("C"));
        assert_eq!(
            lesson_at_or_after(&nodes, None).map(|node| node.id.as_str()),
            Some("A1")
        );
    }

    #[test]
    fn next_lesson_advances_without_jumping_chapters() {
        let nodes = graph();
        let next = |id: &str| next_lesson(&nodes, Some(id)).map(|node| node.id.as_str());
        assert_eq!(next("A1"), Some("A2"));
        // 条目之后是下一节，不是回头讲所属节
        assert_eq!(next("A1x"), Some("A2"));
        assert_eq!(next("A2"), Some("B1"));
        // 停在章上（旧位置）→ 从它的第一节起
        assert_eq!(next("A"), Some("A1"));
        assert_eq!(next("R"), Some("A1"));
        assert_eq!(next("C"), None);
        assert_eq!(
            next_lesson(&nodes, None).map(|node| node.id.as_str()),
            Some("A1")
        );
    }

    #[test]
    fn lesson_node_tells_items_and_group_chapters_apart() {
        let nodes = graph();
        let by_id = |id: &str| nodes.iter().find(|n| n.id == id).unwrap();
        assert!(is_lesson_node(&nodes, by_id("A1")));
        assert!(is_lesson_node(&nodes, by_id("C")));
        assert!(!is_lesson_node(&nodes, by_id("A")));
        assert!(!is_lesson_node(&nodes, by_id("A1x")));
        assert!(!is_lesson_node(&nodes, by_id("R")));
    }
}
