//! 阅读序上的兄弟重排（纯函数）：手排 `↑ ↓` 与画布拖拽落位共用同一套判定。
//!
//! `sort_index` 是**全树阅读序的全局序号**。手排不做「按 parent 分组再排」——那会把整份
//! 读取顺序打乱；两种入口都只**置换这一组兄弟占住的槽位**，其他节点的相对顺序天然不变。
//!
//! 这里只算「该动谁、动到哪」，写库在 [`super::edit_node`]：
//! [`sibling_swap`] 挪一格（返回要交换的两个下标），[`sibling_reorder`] 一次到位。
//!
//! 找兄弟只能靠「同 parent」——树里没有别的同级标记；跨父是「改挂载」，
//! 不是这里的事。

/// 同级上移/下移：返回**要交换的两个数组下标**（`(当前, 目标)`），动不了就 None。
///
/// `order` 是当前阅读序（就是 `list_nodes` 出来的那个数组顺序），元素是
/// `(节点 id, 父 id)`。手排顺序用**交换两个全局序号**实现：不改动任何别的节点，
/// 因此所有非相邻节点的相对顺序天然不变。
pub(super) fn sibling_swap(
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

/// 同级重排（画布拖拽落位）：把 `node_id` 挪到兄弟 `before` **前面**，`None` = 挪到同级末尾。
///
/// 返回该父节点下**新的兄弟顺序**（同父兄弟的 id 序列，长度与原来一致）；顺序没变
/// （落点就是当前位置 / 独苗）返回 `None`。落点不是兄弟一律报错——跨父移动是
/// 「改挂载」那件事，不该从拖拽里偷偷发生。
///
/// 这里只算**兄弟组的内部顺序**，全局序号的置换由调用方做：兄弟各自占着若干槽位，
/// 把这组槽位按新顺序重新填一遍即可，其他节点一个都不动。
pub(super) fn sibling_reorder(
    order: &[(String, Option<String>)],
    node_id: &str,
    before: Option<&str>,
) -> Result<Option<Vec<String>>, String> {
    let (_, parent) = order
        .iter()
        .find(|(id, _)| id == node_id)
        .ok_or_else(|| format!("节点不在阅读序里: {node_id}"))?;
    if let Some(b) = before {
        let (_, target_parent) = order
            .iter()
            .find(|(id, _)| id == b)
            .ok_or_else(|| format!("落点不在阅读序里: {b}"))?;
        if b == node_id {
            return Ok(None);
        }
        if target_parent != parent {
            return Err("只能在同一个父节点下的兄弟之间拖拽排序；跨父请用「挪位」".to_string());
        }
    }
    let siblings: Vec<String> = order
        .iter()
        .filter(|(_, p)| p == parent)
        .map(|(id, _)| id.clone())
        .collect();
    if siblings.len() < 2 {
        return Ok(None);
    }
    let mut rest: Vec<String> = siblings
        .iter()
        .filter(|id| *id != node_id)
        .cloned()
        .collect();
    let at = match before {
        Some(b) => rest
            .iter()
            .position(|id| id == b)
            .ok_or_else(|| format!("落点不在同一组兄弟里: {b}"))?,
        None => rest.len(),
    };
    rest.insert(at, node_id.to_string());
    if rest == siblings {
        Ok(None)
    } else {
        Ok(Some(rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 阅读序：R, A, A1, A1a, B（先序，和 `list_nodes` 的数组顺序同构）。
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

    #[test]
    fn sibling_reorder_inserts_before_a_named_sibling_and_at_the_end_with_none() {
        let o = reading_order(); // R, A, A1, A1a, B
                                 // B 拖到 A 前：兄弟序 [A,B] → [B,A]（A1/A1a 是 A 的后代，不参与）
        assert_eq!(
            sibling_reorder(&o, "B", Some("A")).unwrap(),
            Some(vec!["B".to_string(), "A".to_string()])
        );
        // A 拖到同级末尾（None）
        assert_eq!(
            sibling_reorder(&o, "A", None).unwrap(),
            Some(vec!["B".to_string(), "A".to_string()])
        );
        // 已经在 B 前：落点就是当前位置，不算动
        assert_eq!(sibling_reorder(&o, "A", Some("B")).unwrap(), None);
        // 落到自己身上：no-op
        assert_eq!(sibling_reorder(&o, "A", Some("A")).unwrap(), None);
    }

    #[test]
    fn sibling_reorder_rejects_cross_parent_and_unknown_targets() {
        let o = reading_order();
        // A1 是 A 的孩子，不是 B 的兄弟——拖拽不承担「改挂载」
        assert!(sibling_reorder(&o, "B", Some("A1")).is_err());
        assert!(sibling_reorder(&o, "nope", Some("B")).is_err());
        assert!(sibling_reorder(&o, "B", Some("nope")).is_err());
        // 独苗（A1a 是 A1 唯一的孩子）：没有兄弟可排
        assert_eq!(sibling_reorder(&o, "A1a", None).unwrap(), None);
    }
}
