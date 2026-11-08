//! 节点树的纯函数：深度、后代、移动后的深度预算。
//!
//! 不碰 SQLite，可直接单测。运行期轻编辑（改挂载）要守住全景图的深度硬约束，
//! 判定逻辑在这里，写库在 [`super::edit_node`]。

use std::collections::{HashMap, HashSet};

use super::NodeRow;

/// 父指针表：节点 id → 父 id（根为 None）。
pub(super) type Parents = HashMap<String, Option<String>>;

/// 全景图深度上限（与生成期校验器同源：`graph::MAX_DEPTH`）。
///
/// 默认三层；某个分支内容确实需要时才细分到第 4 层。运行期改挂载也守这个上限。
pub use crate::graph::MAX_DEPTH;

/// 教学单位的最小深度：根（depth 1）是**领域挂载点**，不是一节。
///
/// 课表就是图谱的章节排列，从 depth 2 起：`下一节`（[`super::read_graph`]）、
/// 生成期的起点（[`super::write_path`]）、「开始学习」的目标（`chat::section`）都按它取。
pub const SECTION_MIN_DEPTH: u32 = 2;

/// 这个节点算不算一节（根不是）。
pub fn is_section(node: &NodeRow) -> bool {
    node.depth as u32 >= SECTION_MIN_DEPTH
}

/// 阅读序里 `current` 之后的**第一节**（`current` 缺失或指不到 → 从第一节起）。
///
/// 阅读序见 `read_graph::list_nodes`（手排优先、否则生成顺序）。
pub fn next_section<'a>(nodes: &'a [NodeRow], current: Option<&str>) -> Option<&'a NodeRow> {
    let start = current
        .and_then(|id| nodes.iter().position(|n| n.id == id))
        .map_or(0, |index| index + 1);
    nodes.get(start..)?.iter().find(|n| is_section(n))
}

/// 自 `id` 向上的深度（根 = 1）；父链断裂按根处理，带环保护。
pub(super) fn depth_of(parents: &Parents, id: &str) -> u32 {
    let mut depth = 1u32;
    let mut cur = parents.get(id).cloned().flatten();
    let mut guard = 0usize;
    while let Some(p) = cur {
        guard += 1;
        if guard > parents.len() {
            break;
        }
        depth += 1;
        cur = parents.get(&p).cloned().flatten();
    }
    depth
}

/// `root` 的全部后代（不含自身）。
pub(super) fn descendants(parents: &Parents, root: &str) -> Vec<String> {
    let children = children_index(parents);
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(root.to_string());
    let mut stack: Vec<String> = vec![root.to_string()];
    while let Some(cur) = stack.pop() {
        for child in children
            .get(cur.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if seen.insert(child.to_string()) {
                out.push(child.to_string());
                stack.push(child.to_string());
            }
        }
    }
    out
}

/// 把 `subtree_root` 挂到 `new_parent` 下之后，该子树里的最大**绝对**深度。
pub(super) fn max_depth_after_move(
    parents: &Parents,
    subtree_root: &str,
    new_parent: Option<&str>,
) -> u32 {
    let base = match new_parent {
        Some(p) => depth_of(parents, p) + 1,
        None => 1,
    };
    let children = children_index(parents);
    let mut max = base;
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(subtree_root.to_string());
    let mut stack: Vec<(String, u32)> = vec![(subtree_root.to_string(), base)];
    while let Some((cur, depth)) = stack.pop() {
        max = max.max(depth);
        for child in children
            .get(cur.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if seen.insert(child.to_string()) {
                stack.push((child.to_string(), depth + 1));
            }
        }
    }
    max
}

/// 按父指针重算全部深度（根 = 1）。
pub(super) fn depths(parents: &Parents) -> HashMap<String, u32> {
    parents
        .keys()
        .map(|id| (id.clone(), depth_of(parents, id)))
        .collect()
}

/// 子节点索引。
fn children_index(parents: &Parents) -> HashMap<&str, Vec<&str>> {
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for (id, p) in parents {
        if let Some(p) = p {
            children.entry(p.as_str()).or_default().push(id.as_str());
        }
    }
    children
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R ─ A ─ A1 ─ A1a
    ///   └ B
    fn sample() -> Parents {
        let mut p = Parents::new();
        p.insert("R".into(), None);
        p.insert("A".into(), Some("R".into()));
        p.insert("A1".into(), Some("A".into()));
        p.insert("A1a".into(), Some("A1".into()));
        p.insert("B".into(), Some("R".into()));
        p
    }

    #[test]
    fn depth_counts_from_root_as_one() {
        let p = sample();
        assert_eq!(depth_of(&p, "R"), 1);
        assert_eq!(depth_of(&p, "A"), 2);
        assert_eq!(depth_of(&p, "A1a"), 4);
    }

    #[test]
    fn descendants_excludes_self_and_is_transitive() {
        let p = sample();
        let mut d = descendants(&p, "A");
        d.sort();
        assert_eq!(d, vec!["A1".to_string(), "A1a".to_string()]);
        assert!(descendants(&p, "A1a").is_empty());
    }

    #[test]
    fn moving_deep_subtree_under_shallow_parent_is_rejected_by_depth() {
        let p = sample();
        // 把 A（含 A1、A1a，自身相对深度 0/1/2）挂到 B 下：B 深度 2 → A 变 3 → A1 4 → A1a 5
        let moved = max_depth_after_move(&p, "A", Some("B"));
        assert_eq!(moved, 5);
        assert!(moved > MAX_DEPTH, "5 层应超过上限 {MAX_DEPTH}");
        // 挂到根：A=1 → A1=2 → A1a=3，仍在 4 层上限内
        assert_eq!(max_depth_after_move(&p, "A", None), 3);
    }

    #[test]
    fn depths_recompute_matches_walk() {
        let p = sample();
        let d = depths(&p);
        assert_eq!(d["R"], 1);
        assert_eq!(d["B"], 2);
        assert_eq!(d["A1a"], 4);
    }

    #[test]
    fn cycle_is_survivable() {
        // 人为造环：depth_of 不能死循环
        let mut p = Parents::new();
        p.insert("X".into(), Some("Y".into()));
        p.insert("Y".into(), Some("X".into()));
        assert!(depth_of(&p, "X") >= 1);
    }
}
