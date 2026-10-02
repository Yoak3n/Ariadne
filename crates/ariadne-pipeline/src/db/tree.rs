//! 节点树的纯函数：深度、后代、移动后的深度预算。
//!
//! 不碰 SQLite，可直接单测。运行期轻编辑（改挂载）要守住全景图的深度硬约束，
//! 判定逻辑在这里，写库在 [`super::edit_node`]。

use std::collections::{HashMap, HashSet};

/// 父指针表：节点 id → 父 id（根为 None）。
pub type Parents = HashMap<String, Option<String>>;

/// 全景图深度上限（与生成期校验器 `graph::validate` 一致）。
pub const MAX_DEPTH: u32 = 3;

/// 自 `id` 向上的深度（根 = 1）；父链断裂按根处理，带环保护。
pub fn depth_of(parents: &Parents, id: &str) -> u32 {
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
pub fn descendants(parents: &Parents, root: &str) -> Vec<String> {
    let children = children_index(parents);
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(root.to_string());
    let mut stack: Vec<String> = vec![root.to_string()];
    while let Some(cur) = stack.pop() {
        for child in children.get(cur.as_str()).map(Vec::as_slice).unwrap_or_default() {
            if seen.insert(child.to_string()) {
                out.push(child.to_string());
                stack.push(child.to_string());
            }
        }
    }
    out
}

/// 把 `subtree_root` 挂到 `new_parent` 下之后，该子树里的最大**绝对**深度。
pub fn max_depth_after_move(parents: &Parents, subtree_root: &str, new_parent: Option<&str>) -> u32 {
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
        for child in children.get(cur.as_str()).map(Vec::as_slice).unwrap_or_default() {
            if seen.insert(child.to_string()) {
                stack.push((child.to_string(), depth + 1));
            }
        }
    }
    max
}

/// 按父指针重算全部深度（根 = 1）。
pub fn depths(parents: &Parents) -> HashMap<String, u32> {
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

/// 同级上移/下移：返回**要交换的两个数组下标**（`(当前, 目标)`），动不了就 None。
///
/// `order` 是当前阅读序（就是 `list_nodes` 出来的那个数组顺序），元素是
/// `(节点 id, 父 id)`。手排顺序用**交换两个全局序号**实现：不改动任何别的节点，
/// 因此所有非相邻节点的相对顺序天然不变，也不需要"按 parent 分组再排"这种
/// 会把整份读取顺序打乱的做法。
///
/// 找兄弟只能靠"同 parent"——树里没有别的同级标记。
pub fn sibling_swap(
    order: &[(String, Option<String>)],
    node_id: &str,
    up: bool,
) -> Option<(usize, usize)> {
    let (me, parent) = order.iter().find(|(id, _)| id == node_id)?;
    let mut siblings: Vec<usize> = order
        .iter()
        .enumerate()
        .filter(|(_, (_, p))| p == parent)
        .map(|(i, _)| i)
        .collect();
    siblings.sort_unstable();
    let at = siblings.iter().position(|i| order[*i].0 == *me)?;
    let target = if up {
        at.checked_sub(1)?
    } else {
        let next = at + 1;
        if next >= siblings.len() {
            return None;
        }
        next
    };
    Some((siblings[at], siblings[target]))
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
        assert_eq!(max_depth_after_move(&p, "A", Some("B")), 5);
        // 挂到根：A=1 → A1=2 → A1a=3，刚好在上限内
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

    /// 阅读序：R, A, A1, A1a, B（DFS 先序，和 list_nodes 的数组顺序同构）。
    fn reading_order() -> Vec<(String, Option<String>)> {
        vec![
            ("R".into(), None),
            ("A".into(), Some("R".into())),
            ("A1".into(), Some("A".into())),
            ("A1a".into(), Some("A1".into())),
            ("B".into(), Some("R".into())),
        ]
    }

    #[test]
    fn sibling_swap_only_moves_within_the_same_parent() {
        let o = reading_order();
        // R 的孩子只有 A 和 B（A1/A1a 是 A 的后代，不是兄弟）：
        // A 下移要**跳过整棵子树**换成 B —— 数组里紧挨着的下一个是 A1，但不能选它
        assert_eq!(sibling_swap(&o, "A", false), Some((1, 4)));
        // A 上移：已经是 R 的第一个孩子
        assert_eq!(sibling_swap(&o, "A", true), None);
        // B 上移：和 A 交换
        assert_eq!(sibling_swap(&o, "B", true), Some((4, 1)));
        // B 下移：R 的最后一个孩子
        assert_eq!(sibling_swap(&o, "B", false), None);
        // 独苗（A1 只有一个孩子 A1a）：两个方向都动不了
        assert_eq!(sibling_swap(&o, "A1a", true), None);
        assert_eq!(sibling_swap(&o, "A1a", false), None);
    }

    #[test]
    fn sibling_swap_on_roots_uses_none_as_the_group() {
        // 多个根也是一组"同级"，父都是 None
        let o = vec![
            ("R1".into(), None),
            ("X".into(), Some("R1".into())),
            ("R2".into(), None),
        ];
        assert_eq!(sibling_swap(&o, "R2", true), Some((2, 0)));
        assert_eq!(sibling_swap(&o, "R1", false), Some((0, 2)));
    }
}
