//! 生成中占位卡**接在哪张卡后面**：格子本身由 `layout.ghost` 给（布局已经为它
//! 提前占好一行，其他支线会绕开）。本模块只补锚点与连线种类。
//!
//! - 主干 / 已有轮的支线：接在最后一个轮下面（链式）；
//! - 空支线：从分叉那一轮连过来（叉式）；
//! - 空会话：没有可连的锚点。
//!
//! 纯函数：输入投影树与布局，输出锚点——可 `cargo test`。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};

use crate::features::conversation::layout::{Layout, LinkKind};

/// 占位卡的位置与它接在哪张卡后面。
#[derive(Debug, PartialEq)]
pub struct PendingSpot {
    /// 列（可为负；主干为 0）。
    pub col: i32,
    /// 行号（从 1 起）。
    pub row: u32,
    /// 锚点：`(轮卡 id, 连线种类)`；空会话（一轮都没有）没有锚点。
    pub anchor: Option<(String, LinkKind)>,
}

/// 算占位卡的落点。`branch` 是这一轮落在哪条支线（`None` = 主干）。
///
/// 布局必须是用同一 `pending` 算出来的（`conversation_layout` + `LayoutOptions`）；
/// 没有预留格子（树里还找不到这条支线）时返回 `None`。
pub fn pending_spot(
    tree: &SessionNode,
    layout: &Layout,
    branch: Option<&str>,
) -> Option<PendingSpot> {
    let ghost = layout.ghost?;
    Some(PendingSpot {
        col: ghost.col,
        row: ghost.row,
        anchor: anchor_for(tree, branch),
    })
}

/// 这一轮接在哪张卡后面：本链最后一轮 / 空支线的分叉轮 / 没有。
fn anchor_for(tree: &SessionNode, branch: Option<&str>) -> Option<(String, LinkKind)> {
    let branch_id = branch.unwrap_or(TRUNK_ID);
    let node = find_branch(tree, branch_id)?;
    if let Some(last) = node
        .children
        .iter()
        .rev()
        .find(|child| child.kind == NodeKind::Turn)
    {
        return Some((last.id.clone(), LinkKind::Chain));
    }
    find_parent_turn(tree, branch_id).map(|parent| (parent.id.clone(), LinkKind::Fork))
}

/// 按 id 找分支节点（主干就是根）。
fn find_branch<'a>(node: &'a SessionNode, id: &str) -> Option<&'a SessionNode> {
    if node.kind == NodeKind::Branch && node.id == id {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| find_branch(child, id))
}

/// 找这条支线的**分叉轮**（把支线当孩子挂在身上的那一轮）。
fn find_parent_turn<'a>(node: &'a SessionNode, branch_id: &str) -> Option<&'a SessionNode> {
    if node.kind == NodeKind::Turn
        && node
            .children
            .iter()
            .any(|child| child.kind == NodeKind::Branch && child.id == branch_id)
    {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| find_parent_turn(child, branch_id))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::features::conversation::layout::{
        conversation_layout, Layout, LayoutOptions, Pending,
    };

    fn layout_with(tree: &SessionNode, pending: Pending<'_>) -> Layout {
        conversation_layout(
            tree,
            LayoutOptions {
                pending: Some(pending),
                expanded: HashSet::new(),
            },
        )
    }

    fn branch(id: &str, label: &str, children: Vec<SessionNode>) -> SessionNode {
        SessionNode {
            kind: NodeKind::Branch,
            id: id.into(),
            branch: id.into(),
            label: label.into(),
            fork_seq: 0,
            closed: None,
            resumed: false,
            turn: None,
            seq_start: None,
            seq_end: None,
            duration_ms: None,
            user: None,
            reply: None,
            end: None,
            end_detail: None,
            steps: Vec::new(),
            children,
        }
    }

    fn turn(id: &str, branch: &str, children: Vec<SessionNode>) -> SessionNode {
        SessionNode {
            kind: NodeKind::Turn,
            id: id.into(),
            branch: branch.into(),
            label: String::new(),
            fork_seq: 0,
            closed: None,
            resumed: false,
            turn: Some(1),
            seq_start: None,
            seq_end: None,
            duration_ms: None,
            user: None,
            reply: None,
            end: None,
            end_detail: None,
            steps: Vec::new(),
            children,
        }
    }

    /// 主干：接在最后一轮下面一行，链式连过去。
    #[test]
    fn trunk_ghost_follows_the_last_turn() {
        let tree = branch(
            TRUNK_ID,
            "",
            vec![
                turn("trunk#t1", TRUNK_ID, vec![]),
                turn("trunk#t2", TRUNK_ID, vec![]),
            ],
        );
        let layout = layout_with(&tree, Pending::Trunk);
        let spot = pending_spot(&tree, &layout, None).unwrap();
        assert_eq!(spot.col, 0);
        assert_eq!(spot.row, 3);
        assert_eq!(spot.anchor, Some(("trunk#t2".into(), LinkKind::Chain)));
    }

    /// 支线里有轮：同列接在最后一轮下面。
    #[test]
    fn branch_ghost_stays_in_its_column() {
        let br = branch("br_1", "装饰器", vec![turn("br_1#t2", "br_1", vec![])]);
        let tree = branch(TRUNK_ID, "", vec![turn("trunk#t1", TRUNK_ID, vec![br])]);
        let layout = layout_with(&tree, Pending::Branch("br_1"));
        let spot = pending_spot(&tree, &layout, Some("br_1")).unwrap();
        assert_eq!(spot.col, 1);
        assert_eq!(spot.row, 3, "分叉行是 1，支线第一轮在 2，下一行是 3");
        assert_eq!(spot.anchor, Some(("br_1#t2".into(), LinkKind::Chain)));
    }

    /// 空支线：从分叉轮下一行起；列由布局按两侧空位提前算好。
    #[test]
    fn empty_branch_gets_the_next_free_column() {
        let filled = branch("br_1", "一", vec![turn("br_1#t2", "br_1", vec![])]);
        let empty = branch("br_2", "二", vec![]);
        let tree = branch(
            TRUNK_ID,
            "",
            vec![turn("trunk#t1", TRUNK_ID, vec![filled, empty])],
        );
        let layout = layout_with(&tree, Pending::Branch("br_2"));
        let spot = pending_spot(&tree, &layout, Some("br_2")).unwrap();
        assert_eq!(spot.col, -1);
        assert_eq!(spot.row, 2);
        assert_eq!(spot.anchor, Some(("trunk#t1".into(), LinkKind::Fork)));
    }

    /// 空会话：主干第一格，没有可连的锚点。
    #[test]
    fn empty_session_lands_on_the_first_trunk_slot() {
        let tree = branch(TRUNK_ID, "", vec![]);
        let layout = layout_with(&tree, Pending::Trunk);
        assert_eq!(
            pending_spot(&tree, &layout, None),
            Some(PendingSpot {
                col: 0,
                row: 1,
                anchor: None
            })
        );
    }

    /// 父节点是分支（不是轮）时没有叉可画：接在支线自己的空位，锚点为空。
    #[test]
    fn branch_without_a_fork_turn_has_no_anchor() {
        let lone = branch("br_2", "二", vec![]);
        let br1 = branch("br_1", "一", vec![turn("br_1#t1", "br_1", vec![]), lone]);
        let tree = branch(TRUNK_ID, "", vec![turn("trunk#t1", TRUNK_ID, vec![br1])]);
        let layout = layout_with(&tree, Pending::Branch("br_2"));
        let spot = pending_spot(&tree, &layout, Some("br_2")).unwrap();
        assert_eq!((spot.col, spot.row), (2, 2));
        assert_eq!(spot.anchor, None);
    }

    /// 树里还没有这条支线（重载没到）：不猜格子，宁可不画占位卡。
    #[test]
    fn missing_branch_has_no_spot() {
        let tree = branch(TRUNK_ID, "", vec![turn("trunk#t1", TRUNK_ID, vec![])]);
        let layout = layout_with(&tree, Pending::Branch("br_9"));
        assert_eq!(pending_spot(&tree, &layout, Some("br_9")), None);
    }
}
