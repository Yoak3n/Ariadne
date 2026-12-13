//! 会话树的形状问题（纯函数）：一条链自己的轮数、子树里有没有轮、整棵树的规模。
//!
//! 布局用前两个决定占几行、要不要占列；统计（头部「N 轮 · M 条支线」）用第三个。
//! 折叠的轮卡仍算进统计——它们只是不在画布上展开。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode};

/// 某个分支节点自己的轮（直接孩子里的 Turn）。
pub fn direct_turns(node: &SessionNode) -> u32 {
    node.children
        .iter()
        .filter(|child| child.kind == NodeKind::Turn)
        .count() as u32
}

/// 这棵子树里有没有轮。
pub fn subtree_has_turns(node: &SessionNode) -> bool {
    if node.kind == NodeKind::Turn {
        return true;
    }
    node.children.iter().any(subtree_has_turns)
}

/// 整棵会话树的轮数 / 支线数（含折叠收起的）。
pub fn totals(node: &SessionNode) -> (usize, usize) {
    fn walk(node: &SessionNode, root: bool, turns: &mut usize, branches: &mut usize) {
        match node.kind {
            NodeKind::Turn => *turns += 1,
            NodeKind::Branch => {
                if !root && (node.closed.is_some() || subtree_has_turns(node)) {
                    *branches += 1;
                }
            }
        }
        for child in &node.children {
            walk(child, false, turns, branches);
        }
    }
    let mut turns = 0;
    let mut branches = 0;
    walk(node, true, &mut turns, &mut branches);
    (turns, branches)
}
