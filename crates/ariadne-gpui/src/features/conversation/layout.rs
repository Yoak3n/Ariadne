//! 会话画布布局：**主干竖着长，支线贴着自己的分叉卡在两侧找空位**。
//!
//! 口径：
//! - **列不是分给某条支线一辈子的**：一条支线只占它自己那几行（一段竖直的卡片带）；
//!   这段结束后，这一列下方的空位可以被后面岔出的支线复用。支线隔多远都不再互相挤。
//! - **每次分叉左右两边都看**：优先贴父卡最近的一列；两边都能接在分叉行下一行时，
//!   主干的支线按全画布的分叉先后左右交替（不是按「父节点的第几个孩子」——那样
//!   从不同轮岔出的支线会全部挤向右边，左边永远空着）。
//! - **被占时比距离**：往下让几行 vs 往外跳一列，取更近的；嵌套支线因此会填进空隙，
//!   而不是一路向右排队。
//! - **生成中那一轮先占位**：布局把占位卡也算进占用，其他支线提前让开；
//!   轮落库时同一格换成真卡，整张画布不二次跳格。
//! - **折叠支线只画一张摘要卡**：摘要卡占支线的第一行，原来的轮卡收在它下面；
//!   点摘要卡展开/收起。折叠支线的子支线跟着一起收起（它们已经收进摘要里）。
//! - 分支不落名字（内容说话）；摘要卡是唯一带「分支 N / 已折叠」字样的地方。
//!
//! 纯函数：不碰 gpui、不碰 IO，输入投影树输出坐标——可 `cargo test`。

use std::collections::HashSet;

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};

use self::lanes::{allocate, Lane};
use self::tree::{direct_turns, subtree_has_turns, totals};

mod lanes;
mod tree;

/// 列间距（卡片留白），与 web 版同值。
pub const COL_GAP: f32 = 44.0;
/// 行间距（卡片留白），与 web 版同值。
pub const ROW_GAP: f32 = 28.0;

/// 一个已定位的轮。
#[derive(Debug, PartialEq)]
pub struct Placed {
    /// 轮键（`br_1#t5`）。
    pub id: String,
    /// 所在列（主干 0，左支线为负）。
    pub col: i32,
    /// 行号（从 1 起）。
    pub row: u32,
}

/// 折叠支线的摘要卡：占支线第一行，展开时轮卡在它下面。
#[derive(Debug, PartialEq)]
pub struct SummaryCard {
    /// 支线 id（`br_7`）。
    pub branch: String,
    /// 折叠摘要正文。
    pub text: String,
    pub col: i32,
    pub row: u32,
    /// 轮卡是否展开在下面（false = 只显示这张摘要卡）。
    pub expanded: bool,
    /// 这条支线有几轮（收起时被隐藏的张数，展开按钮上要报出来）。
    pub turns: u32,
    /// 分叉轮 id（画叉线用；分支节点下没有分叉轮时为 `None`）。
    pub anchor: Option<String>,
}

/// 生成中那一轮的预留位置（只占位、不是卡片）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ghost {
    pub col: i32,
    pub row: u32,
}

/// 连线种类。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LinkKind {
    /// 同一条链（主干或某条支线）上相邻的两轮。
    Chain,
    /// 某一轮岔出的支线：从那一轮连到支线第一张轮卡。
    Fork,
}

/// 一条连线。空支线（还没有轮）连不出来，也就不产生连线。
#[derive(Debug, PartialEq)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub kind: LinkKind,
}

/// 生成中的这一轮落在哪条链：主干，或某条支线。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pending<'a> {
    Trunk,
    Branch(&'a str),
}

/// 布局输入：生成中的那一轮 + 已展开的折叠支线。
#[derive(Debug, Default)]
pub struct LayoutOptions<'a> {
    pub pending: Option<Pending<'a>>,
    /// 点开过的折叠支线 id（默认折叠）。
    pub expanded: HashSet<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Layout {
    /// 画布上可见的轮卡（折叠支线的轮卡在收起时不在其中）。
    pub turns: Vec<Placed>,
    /// 折叠支线的摘要卡。
    pub summaries: Vec<SummaryCard>,
    pub links: Vec<Link>,
    /// 生成中那一轮预留的格子（占位卡画在这里）。
    pub ghost: Option<Ghost>,
    /// 整棵会话树的轮数（含折叠收起的）。
    pub total_turns: usize,
    /// 整棵会话树的支线数（含折叠收起的）。
    pub total_branches: usize,
}

/// 由会话树算出字符网格布局（主干在左上，时间往下）。
pub fn conversation_layout(root: &SessionNode, options: LayoutOptions<'_>) -> Layout {
    let (total_turns, total_branches) = totals(root);
    let mut walker = Walker {
        lanes: Vec::new(),
        out: Layout {
            total_turns,
            total_branches,
            ..Layout::default()
        },
        pending: options.pending,
        expanded: options.expanded,
        prefer_right: true,
    };
    walker.walk_branch(root, 0, 0, None);
    walker.out
}

/// 一次布局的遍历状态：已占行段 + 输出 + 占位目标 + 折叠展开 + 主干方向。
struct Walker<'a> {
    lanes: Vec<Lane>,
    out: Layout,
    pending: Option<Pending<'a>>,
    expanded: HashSet<String>,
    /// 主干的支线左右交替的方向（每分叉一次翻转）。
    prefer_right: bool,
}

impl Walker<'_> {
    /// 这条分支是不是占位卡的目标（占位卡按它提前占一格）。
    fn pending_matches(&self, node: &SessionNode) -> bool {
        match self.pending {
            Some(Pending::Trunk) => node.id == TRUNK_ID,
            Some(Pending::Branch(id)) => node.kind == NodeKind::Branch && node.id == id,
            None => false,
        }
    }

    /// 已折叠（有摘要且折叠后没再续上）的支线：画一张摘要卡，轮卡收起。
    fn is_folded(&self, node: &SessionNode) -> bool {
        node.kind == NodeKind::Branch && node.closed.is_some() && !node.resumed
    }

    /// 这条折叠支线的轮卡现在是否展开（点开了，或正有一轮在里面生成）。
    fn shows_turns(&self, node: &SessionNode) -> bool {
        !self.is_folded(node) || self.expanded.contains(&node.id) || self.pending_matches(node)
    }

    /// 这条分支要占几行：折叠摘要卡 + 可见的轮 + 生成中那一格。
    fn lane_span(&self, node: &SessionNode) -> u32 {
        let turns = direct_turns(node);
        let ghost = u32::from(self.pending_matches(node));
        if self.is_folded(node) {
            1 + if self.shows_turns(node) {
                turns + ghost
            } else {
                0
            }
        } else {
            turns + ghost
        }
    }

    /// 走一条链：`anchor` 是第一个轮上面那一行（分叉行 / 支线起点）。
    /// `fork` 是分叉轮 id（分支节点下的支线没有分叉轮，为 `None`）。
    fn walk_branch(&mut self, node: &SessionNode, col: i32, anchor: u32, fork: Option<String>) {
        let folded = self.is_folded(node);
        let content_anchor = if folded { anchor + 1 } else { anchor };
        if folded {
            self.out.summaries.push(SummaryCard {
                branch: node.id.clone(),
                text: node.closed.clone().unwrap_or_default(),
                col,
                row: anchor + 1,
                expanded: self.shows_turns(node),
                turns: direct_turns(node),
                anchor: fork,
            });
            // 收起时整棵子树都不画：子支线已经收进摘要里了。
            if !self.shows_turns(node) {
                return;
            }
        }

        let mut next_row = content_anchor + 1;
        let mut prev_turn: Option<&str> = None;
        for child in &node.children {
            match child.kind {
                NodeKind::Turn => {
                    // 链内相邻轮：同一条链上的轮按顺序竖着连成一条。
                    if let Some(prev) = prev_turn {
                        self.out.links.push(Link {
                            from: prev.to_string(),
                            to: child.id.clone(),
                            kind: LinkKind::Chain,
                        });
                    }
                    prev_turn = Some(child.id.as_str());
                    self.walk_turn(child, col, next_row);
                    next_row += 1;
                }
                NodeKind::Branch => {
                    let span = self.lane_span(child);
                    if span == 0 {
                        // 自己没有轮、但有子支线：不占列，子树挂回当前位置。
                        if subtree_has_turns(child) {
                            self.walk_branch(child, col, content_anchor, None);
                        }
                        continue;
                    }
                    let (c, at) = allocate(
                        &mut self.lanes,
                        col,
                        content_anchor,
                        span,
                        self.prefer_right,
                    );
                    self.walk_branch(child, c, at, None);
                    // 挂在主干节点（不是某一轮）上的支线也算主干分叉：同样左右交替。
                    if col == 0 {
                        self.prefer_right = !self.prefer_right;
                    }
                }
            }
        }
        // 生成中的那一轮接在本链最后一个轮下面（没有轮就是链的第一格）。
        if self.pending_matches(node) {
            let turns = next_row - content_anchor - 1;
            self.out.ghost = Some(Ghost {
                col,
                row: content_anchor + turns + 1,
            });
        }
    }

    /// 放一轮卡片，并给它身上的支线各找一列。
    fn walk_turn(&mut self, node: &SessionNode, col: i32, row: u32) {
        self.out.turns.push(Placed {
            id: node.id.clone(),
            col,
            row,
        });
        for child in &node.children {
            if child.kind != NodeKind::Branch {
                continue;
            }
            let span = self.lane_span(child);
            if span == 0 {
                if subtree_has_turns(child) {
                    self.walk_branch(child, col, row, None);
                }
                continue;
            }
            let (c, anchor) = allocate(&mut self.lanes, col, row, span, self.prefer_right);
            // 分叉连线：这一轮 → 支线第一张轮卡（折叠支线连到摘要卡，由画布补）。
            if !self.is_folded(child) {
                if let Some(first) = child
                    .children
                    .iter()
                    .find(|child| child.kind == NodeKind::Turn)
                {
                    self.out.links.push(Link {
                        from: node.id.clone(),
                        to: first.id.clone(),
                        kind: LinkKind::Fork,
                    });
                }
            }
            self.walk_branch(child, c, anchor, Some(node.id.clone()));
            // 主干上的分叉：下一条支线换一边，左右都被用起来。
            if col == 0 {
                self.prefer_right = !self.prefer_right;
            }
        }
    }
}

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod fold_tests;
#[cfg(test)]
mod tests;
