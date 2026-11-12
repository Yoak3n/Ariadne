//! 生成中占位卡**落在哪一格**：新卡片将来落库的那一格。
//!
//! 与 web `useConversationCanvas` 的 `pendingSpot` 同一口径：
//! - 行 = 这条链的下一个链内序号（同一条链的最后一轮下面一行；空支线从分叉轮下一行起）；
//! - 列 = 这条支线自己的列（空支线按布局同一规则提前算出，卡片一到原地换人）；
//! - 锚点 = 从哪张轮卡连线过来（链：最后一轮；叉：分叉那一轮；空会话没有锚点）。
//!
//! 纯函数：输入投影树与布局，输出坐标与锚点——可 `cargo test`。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};

use crate::features::conversation::layout::{self, Layout, LinkKind};

/// 占位卡的位置与它接在哪张卡后面。
#[derive(Debug, PartialEq)]
pub(crate) struct PendingSpot {
    /// 列（可为负；主干为 0）。
    pub col: i32,
    /// 链内行号（从 1 起）。
    pub row: u32,
    /// 锚点：`(轮卡 id, 连线种类)`；空会话（一轮都没有）没有锚点。
    pub anchor: Option<(String, LinkKind)>,
}

/// 算占位卡落点。`branch` 是这一轮落在哪条支线（`None` = 主干）。
pub(crate) fn pending_spot(
    tree: &SessionNode,
    layout: &Layout,
    branch: Option<&str>,
) -> PendingSpot {
    let branch_id = branch.unwrap_or(TRUNK_ID);
    let node = find_branch(tree, branch_id);

    // 1. 这条链上已经有轮：接在最后一轮下面（链内序号 +1）。
    if let Some(last) = node.and_then(|node| {
        node.children
            .iter()
            .rev()
            .find(|child| child.kind == NodeKind::Turn)
    }) {
        if let Some(at) = layout.turns.iter().find(|placed| placed.id == last.id) {
            return PendingSpot {
                col: at.col,
                row: at.row + 1,
                anchor: Some((last.id.clone(), LinkKind::Chain)),
            };
        }
    }

    // 2. 空支线：从分叉那一轮的下一行起；列按布局的同一规则提前算。
    if let Some(parent) = find_parent_turn(tree, branch_id) {
        if let Some(at) = layout.turns.iter().find(|placed| placed.id == parent.id) {
            let index = sibling_index(parent, branch_id);
            let mut used: Vec<i32> = layout
                .turns
                .iter()
                .map(|placed| placed.col)
                .chain(layout.branches.iter().map(|chip| chip.col))
                .collect();
            // 主干恒占第 0 列：外扩钻到主线那一列要把主线算成已占。
            used.push(0);
            return PendingSpot {
                col: layout::next_branch_col(at.col, index, &used),
                row: at.row + 1,
                anchor: Some((parent.id.clone(), LinkKind::Fork)),
            };
        }
    }

    // 3. 空会话：第一节长在主干第一格。
    PendingSpot {
        col: 0,
        row: 1,
        anchor: None,
    }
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

/// 这条支线在父轮身上的顺序（只数**有轮**的兄弟支线，0 起）——
/// 与布局分配列的顺序同一口径。
fn sibling_index(parent: &SessionNode, branch_id: &str) -> usize {
    let mut index = 0;
    for child in &parent.children {
        if child.kind != NodeKind::Branch {
            continue;
        }
        if child.id == branch_id {
            return index;
        }
        if layout::has_turns(child) {
            index += 1;
        }
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::conversation::layout::conversation_layout;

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
        let layout = conversation_layout(&tree);
        let spot = pending_spot(&tree, &layout, None);
        assert_eq!(spot.col, 0);
        assert_eq!(spot.row, 3);
        assert_eq!(spot.anchor, Some(("trunk#t2".into(), LinkKind::Chain)));
    }

    /// 支线里有轮：同列接在最后一轮下面。
    #[test]
    fn branch_ghost_stays_in_its_column() {
        let br = branch("br_1", "装饰器", vec![turn("br_1#t2", "br_1", vec![])]);
        let tree = branch(TRUNK_ID, "", vec![turn("trunk#t1", TRUNK_ID, vec![br])]);
        let layout = conversation_layout(&tree);
        let spot = pending_spot(&tree, &layout, Some("br_1"));
        assert_eq!(spot.col, 1);
        assert_eq!(spot.row, 3, "分叉行是 2，支线第一轮在 2，下一行是 3");
        assert_eq!(spot.anchor, Some(("br_1#t2".into(), LinkKind::Chain)));
    }

    /// 空支线：从分叉轮下一行起，列按「主干两侧交替」提前算好。
    #[test]
    fn empty_branch_gets_the_next_free_column() {
        // 主干 t1 下：一条已有轮的支线（拿 +1），再加一条空支线（应拿 -1）。
        let filled = branch("br_1", "一", vec![turn("br_1#t2", "br_1", vec![])]);
        let empty = branch("br_2", "二", vec![]);
        let tree = branch(
            TRUNK_ID,
            "",
            vec![turn("trunk#t1", TRUNK_ID, vec![filled, empty])],
        );
        let layout = conversation_layout(&tree);
        let spot = pending_spot(&tree, &layout, Some("br_2"));
        assert_eq!(spot.col, -1);
        assert_eq!(spot.row, 2);
        assert_eq!(spot.anchor, Some(("trunk#t1".into(), LinkKind::Fork)));
    }

    /// 空会话：主干第一格，没有可连的锚点。
    #[test]
    fn empty_session_lands_on_the_first_trunk_slot() {
        let tree = branch(TRUNK_ID, "", vec![]);
        let layout = conversation_layout(&tree);
        assert_eq!(
            pending_spot(&tree, &layout, None),
            PendingSpot {
                col: 0,
                row: 1,
                anchor: None
            }
        );
    }

    /// 父节点是分支（不是轮）时没有叉可画：退回主干第一格（与 web 同口径）。
    #[test]
    fn branch_without_a_fork_turn_falls_back() {
        // br_2 与 br_1 的轮平级，挂在分支节点下，不是挂在某一轮身上。
        let lone = branch("br_2", "二", vec![]);
        let br1 = branch("br_1", "一", vec![turn("br_1#t1", "br_1", vec![]), lone]);
        let tree = branch(TRUNK_ID, "", vec![turn("trunk#t1", TRUNK_ID, vec![br1])]);
        let layout = conversation_layout(&tree);
        let spot = pending_spot(&tree, &layout, Some("br_2"));
        assert_eq!((spot.col, spot.row), (0, 1));
        assert_eq!(spot.anchor, None);
    }
}
