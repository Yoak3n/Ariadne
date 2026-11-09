//! 会话画布布局：**主干竖着长，分支左右岔**（对话是时间线，不是导图）。
//!
//! 口径与 web 版 `conversation-layout.ts` 逐条对齐：
//! - **列 = 分支层级**：主干第 0 列；主干的支线左右交替（先右后左），支线的支线往
//!   自己那一侧外扩，就近找第一个空列。列号可为负。
//! - **行 = 链内序号**：主干从第 1 行起往下；支线的轮从分叉行的下一行起。
//!   不用全局轮号——后创建却从早期分出的支线不被甩到远处（2026-10-19 用户定口径）。
//! - 分支不落卡片（一张卡 = 一轮）；空支线（没有轮）不占列也不占位。
//!   层级靠**连线**表达：链内相邻轮竖着连成一条，分叉轮横着连到支线第一轮；
//!   支线 chip（名字 + 折叠摘要）只是钉在分叉行上的标注，不参与连线。
//!
//! 纯函数：不碰 gpui、不碰 IO，输入投影树输出坐标——可 `cargo test`。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode};

/// 列间距（卡片留白），与 web 版同值。
pub(crate) const COL_GAP: f32 = 44.0;
/// 行间距（卡片留白），与 web 版同值。
pub(crate) const ROW_GAP: f32 = 28.0;

/// 一个已定位的轮。
#[derive(Debug, PartialEq)]
pub(crate) struct Placed {
    /// 轮键（`br_1#t5`）。
    pub id: String,
    /// 所在列（主干 0，左支线为负）。
    pub col: i32,
    /// 链内行号（从 1 起）。
    pub row: u32,
}

/// 支线标注（不是卡：只是一枚名字 chip，钉在它岔出的那行）。
#[derive(Debug, PartialEq)]
pub(crate) struct BranchChip {
    pub id: String,
    pub label: String,
    pub closed: Option<String>,
    pub col: i32,
    pub row: u32,
}

/// 连线种类。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LinkKind {
    /// 同一条链（主干或某条支线）上相邻的两轮。
    Chain,
    /// 某一轮岔出的支线：从那一轮连到支线第一张轮卡。
    Fork,
}

/// 一条连线。空支线（还没有轮）连不出来，也就不产生连线。
#[derive(Debug, PartialEq)]
pub(crate) struct Link {
    pub from: String,
    pub to: String,
    pub kind: LinkKind,
}

#[derive(Debug, Default)]
pub(crate) struct Layout {
    pub turns: Vec<Placed>,
    pub branches: Vec<BranchChip>,
    pub links: Vec<Link>,
}

/// 这棵子树里有没有轮（没有就不占列——空支线占列会把兄弟支线整列推开）。
pub(crate) fn has_turns(node: &SessionNode) -> bool {
    if node.kind == NodeKind::Turn {
        return true;
    }
    node.children.iter().any(has_turns)
}

/// 下一条支线占哪一列：主干两侧交替（先右），支线的支线往自己那一侧外扩。
/// `index` 是它在父节点的**有轮的**孩子里的顺序（0 起）。
fn next_branch_col(parent_col: i32, index: usize, used: &[i32]) -> i32 {
    let to_right = if parent_col == 0 {
        index.is_multiple_of(2)
    } else {
        parent_col > 0
    };
    let mut step = 1i32;
    loop {
        let candidate = parent_col + if to_right { step } else { -step };
        if !used.contains(&candidate) {
            return candidate;
        }
        step += 1;
    }
}

fn walk(node: &SessionNode, col: i32, row: u32, used: &mut Vec<i32>, out: &mut Layout) {
    match node.kind {
        NodeKind::Turn => {
            out.turns.push(Placed {
                id: node.id.clone(),
                col,
                row,
            });
            // 挂在这一轮身上的子支线：坐在这轮的行上、按「主干交替 / 支线外扩」分列。
            let mut index = 0usize;
            for child in &node.children {
                if !has_turns(child) {
                    continue;
                }
                // 分叉连线：这一轮 → 支线第一张轮卡（空支线在上面的 has_turns 已跳过）。
                if let Some(first) = child.children.iter().find(|c| c.kind == NodeKind::Turn) {
                    out.links.push(Link {
                        from: node.id.clone(),
                        to: first.id.clone(),
                        kind: LinkKind::Fork,
                    });
                }
                let c = next_branch_col(col, index, used);
                used.push(c);
                out.branches.push(BranchChip {
                    id: child.id.clone(),
                    label: child.label.clone(),
                    closed: child.closed.clone(),
                    col: c,
                    row,
                });
                walk(child, c, row, used, out);
                index += 1;
            }
        }
        NodeKind::Branch => {
            let mut next_row = row + 1;
            let mut index = 0usize;
            // 链内相邻轮：同一条链上的轮按顺序竖着连成一条。
            let mut prev_turn: Option<&str> = None;
            for child in &node.children {
                match child.kind {
                    NodeKind::Turn => {
                        if let Some(prev) = prev_turn {
                            out.links.push(Link {
                                from: prev.to_string(),
                                to: child.id.clone(),
                                kind: LinkKind::Chain,
                            });
                        }
                        prev_turn = Some(child.id.as_str());
                        walk(child, col, next_row, used, out);
                        next_row += 1;
                    }
                    NodeKind::Branch => {
                        if !has_turns(child) {
                            continue;
                        }
                        let c = next_branch_col(col, index, used);
                        used.push(c);
                        out.branches.push(BranchChip {
                            id: child.id.clone(),
                            label: child.label.clone(),
                            closed: child.closed.clone(),
                            col: c,
                            row,
                        });
                        walk(child, c, row, used, out);
                        index += 1;
                    }
                }
            }
        }
    }
}

/// 由会话树算出竖向布局（主干在左上，时间往下）。
pub(crate) fn conversation_layout(root: &SessionNode) -> Layout {
    // 主干恒占第 0 列。
    let mut used = vec![0];
    let mut out = Layout::default();
    walk(root, 0, 0, &mut used, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn turn(id: &str) -> SessionNode {
        SessionNode {
            kind: NodeKind::Turn,
            id: id.into(),
            branch: "trunk".into(),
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
            children: Vec::new(),
        }
    }

    #[test]
    fn trunk_turns_stack_down_column_zero() {
        let tree = branch("trunk", "", vec![turn("t1"), turn("t2")]);
        let layout = conversation_layout(&tree);
        assert_eq!(
            layout.turns,
            vec![
                Placed {
                    id: "t1".into(),
                    col: 0,
                    row: 1
                },
                Placed {
                    id: "t2".into(),
                    col: 0,
                    row: 2
                },
            ]
        );
        assert!(layout.branches.is_empty());
        assert_eq!(
            layout.links,
            vec![Link {
                from: "t1".into(),
                to: "t2".into(),
                kind: LinkKind::Chain
            }]
        );
    }

    /// 从某轮分叉：支线挂在那一轮的 children 下（fork 定位到轮的正常路径）。
    /// 支线的轮从分叉行的下一行起（链内序号），支线 chip 钉在分叉行。
    #[test]
    fn branch_turns_start_below_the_fork_row() {
        // trunk → t1（第 1 行）→ br_1 从 t1 分叉
        let t1 = SessionNode {
            children: vec![branch("br_1", "装饰器", vec![turn("t3")])],
            ..turn("t1")
        };
        let tree = branch("trunk", "", vec![t1]);
        let layout = conversation_layout(&tree);
        assert_eq!(
            layout.turns,
            vec![
                Placed {
                    id: "t1".into(),
                    col: 0,
                    row: 1
                },
                Placed {
                    id: "t3".into(),
                    col: 1,
                    row: 2
                },
            ]
        );
        assert_eq!(layout.branches.len(), 1);
        assert_eq!(layout.branches[0].col, 1);
        assert_eq!(layout.branches[0].row, 1, "chip 钉在分叉那一行");
        assert_eq!(
            layout.links,
            vec![Link {
                from: "t1".into(),
                to: "t3".into(),
                kind: LinkKind::Fork
            }],
            "分叉轮连到支线第一轮"
        );
    }

    /// 支线里多轮：第一轮接分叉连线，其后相邻轮竖着连成一条。
    #[test]
    fn branch_turns_chain_after_the_fork() {
        let t1 = SessionNode {
            children: vec![branch("br_1", "装饰器", vec![turn("t2"), turn("t3")])],
            ..turn("t1")
        };
        let tree = branch("trunk", "", vec![t1]);
        let layout = conversation_layout(&tree);
        assert_eq!(
            layout.links,
            vec![
                Link {
                    from: "t1".into(),
                    to: "t2".into(),
                    kind: LinkKind::Fork
                },
                Link {
                    from: "t2".into(),
                    to: "t3".into(),
                    kind: LinkKind::Chain
                },
            ]
        );
    }

    /// 主干的支线左右交替：第 1 条右 (+1)，第 2 条左 (-1)。
    #[test]
    fn trunk_branches_alternate_sides() {
        let tree = branch(
            "trunk",
            "",
            vec![
                turn("t1"),
                branch("br_1", "一", vec![turn("t2")]),
                branch("br_2", "二", vec![turn("t3")]),
            ],
        );
        let layout = conversation_layout(&tree);
        let cols: Vec<i32> = layout.branches.iter().map(|b| b.col).collect();
        assert_eq!(cols, vec![1, -1]);
    }

    /// 空支线不占列：后面那条有轮的支线仍拿 +1。
    #[test]
    fn empty_branch_occupies_no_column() {
        let tree = branch(
            "trunk",
            "",
            vec![
                turn("t1"),
                branch("br_empty", "空", vec![]),
                branch("br_2", "有轮", vec![turn("t2")]),
            ],
        );
        let layout = conversation_layout(&tree);
        assert!(layout.branches.iter().all(|b| b.id != "br_empty"));
        assert_eq!(layout.branches[0].col, 1);
    }
}
