//! 框架画布布局：左→右树形排布（纯函数，可单测）。
//!
//! 叶子按行铺开，父节点纵向居中于子节点；同层 x = 深度 × (卡宽 + 横间距)。
//! 画布坐标只在这里算，渲染层只加平移/缩放。

use super::DraftNode;

/// 卡片宽（内容坐标）。
pub(crate) const CARD_W: f32 = 200.0;
/// 卡片高。
pub(crate) const CARD_H: f32 = 52.0;
/// 相邻层横向间距。
pub(crate) const GAP_X: f32 = 64.0;
/// 叶子行间距。
pub(crate) const GAP_Y: f32 = 18.0;

/// 一个已定位节点。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlacedNode {
    /// 节点 id。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 内容坐标 x（左边缘）。
    pub x: f32,
    /// 内容坐标 y（上边缘）。
    pub y: f32,
    /// 深度（根 = 1）。
    pub depth: u32,
    /// 是否有子节点。
    pub has_children: bool,
}

/// 一张画布的布局结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Layout {
    /// 节点。
    pub nodes: Vec<PlacedNode>,
    /// 父子连线（父 id, 子 id）。
    pub links: Vec<(String, String)>,
    /// 内容宽。
    pub width: f32,
    /// 内容高。
    pub height: f32,
}

/// 拖拽落点：成为子节点 / 插到前面 / 插到后面。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DropZone {
    Child,
    Before,
    After,
}

/// 内容坐标 → 落点（`exclude` 命中的节点都跳过：被拖节点及其子树）。
///
/// 卡片上下各放宽半个行距：卡片之间的空白也算前/后落点，用户不必精确压住卡片边。
pub(crate) fn drop_at_excluding(
    layout: &Layout,
    x: f32,
    y: f32,
    exclude: impl Fn(&str) -> bool,
) -> Option<(String, DropZone)> {
    let pad = GAP_Y / 2.0;
    for node in &layout.nodes {
        if exclude(&node.id) {
            continue;
        }
        if x >= node.x && x <= node.x + CARD_W && y >= node.y - pad && y <= node.y + CARD_H + pad {
            let relative = (y - node.y) / CARD_H;
            let zone = if relative < 0.25 {
                DropZone::Before
            } else if relative > 0.75 {
                DropZone::After
            } else {
                DropZone::Child
            };
            return Some((node.id.clone(), zone));
        }
    }
    None
}

/// 排布一棵树。
pub(crate) fn layout(root: &DraftNode) -> Layout {
    let mut out = Layout::default();
    let mut cursor = 0.0f32;
    assign(root, 1, &mut cursor, &mut out);
    out.width = out
        .nodes
        .iter()
        .map(|node| node.x + CARD_W)
        .fold(0.0f32, f32::max);
    out.height = (cursor - GAP_Y).max(0.0);
    out
}

/// 返回本子树的纵向中心 y。
fn assign(node: &DraftNode, depth: u32, cursor: &mut f32, out: &mut Layout) -> f32 {
    let x = (depth.saturating_sub(1) as f32) * (CARD_W + GAP_X);
    let y = if node.children.is_empty() {
        let y = *cursor;
        *cursor += CARD_H + GAP_Y;
        y
    } else {
        let mut first = 0.0f32;
        let mut last = 0.0f32;
        for (index, child) in node.children.iter().enumerate() {
            let child_y = assign(child, depth + 1, cursor, out);
            if index == 0 {
                first = child_y;
            }
            last = child_y;
            out.links.push((node.id.clone(), child.id.clone()));
        }
        (first + last) / 2.0
    };
    out.nodes.push(PlacedNode {
        id: node.id.clone(),
        label: node.label.clone(),
        x,
        y,
        depth,
        has_children: !node.children.is_empty(),
    });
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop_at(layout: &Layout, x: f32, y: f32, drag_id: &str) -> Option<(String, DropZone)> {
        drop_at_excluding(layout, x, y, |id| id == drag_id)
    }

    fn node(id: &str, label: &str, children: Vec<DraftNode>) -> DraftNode {
        DraftNode {
            id: id.into(),
            label: label.into(),
            children,
        }
    }

    fn tree() -> DraftNode {
        node(
            "r",
            "根",
            vec![
                node("a", "章一", vec![node("a1", "节一", vec![])]),
                node("b", "章二", vec![]),
            ],
        )
    }

    #[test]
    fn parents_are_centered_over_their_children() {
        let layout = layout(&tree());
        let a = layout.nodes.iter().find(|n| n.id == "a").unwrap();
        let a1 = layout.nodes.iter().find(|n| n.id == "a1").unwrap();
        assert_eq!(a.y, a1.y, "单子节点时父与子同高");
        assert_eq!(a.x, CARD_W + GAP_X);
        assert_eq!(a1.x, (CARD_W + GAP_X) * 2.0);
    }

    #[test]
    fn leaves_stack_and_parents_sit_between_them() {
        let root = node(
            "r",
            "根",
            vec![node("a", "甲", vec![]), node("b", "乙", vec![])],
        );
        let layout = layout(&root);
        let a = layout.nodes.iter().find(|n| n.id == "a").unwrap();
        let b = layout.nodes.iter().find(|n| n.id == "b").unwrap();
        let r = layout.nodes.iter().find(|n| n.id == "r").unwrap();
        assert!(a.y < b.y);
        assert_eq!(r.y, (a.y + b.y) / 2.0);
        assert_eq!(layout.height, CARD_H + GAP_Y + CARD_H);
    }

    #[test]
    fn links_follow_the_tree() {
        let layout = layout(&tree());
        assert!(layout.links.contains(&("r".into(), "a".into())));
        assert!(layout.links.contains(&("a".into(), "a1".into())));
        assert!(layout.links.contains(&("r".into(), "b".into())));
    }

    #[test]
    fn drop_zones_are_top_before_middle_child_bottom_after() {
        let layout = layout(&tree());
        let a = layout.nodes.iter().find(|n| n.id == "a").unwrap();
        let x = a.x + 10.0;
        assert_eq!(
            drop_at(&layout, x, a.y + 2.0, "r").unwrap().1,
            DropZone::Before
        );
        assert_eq!(
            drop_at(&layout, x, a.y + CARD_H / 2.0, "r").unwrap().1,
            DropZone::Child
        );
        assert_eq!(
            drop_at(&layout, x, a.y + CARD_H - 2.0, "r").unwrap().1,
            DropZone::After
        );
        assert!(drop_at(&layout, x, a.y + 2.0, "a").is_none(), "跳过自己");
        assert!(drop_at(&layout, -10.0, -10.0, "r").is_none(), "空白处");
    }

    #[test]
    fn gaps_between_cards_are_after_or_before_drops() {
        let layout = layout(&tree());
        let a = layout.nodes.iter().find(|n| n.id == "a").unwrap();
        let b = layout.nodes.iter().find(|n| n.id == "b").unwrap();
        let x = a.x + 10.0;
        // a 下方的空白：算 a 的 After。
        let (target, zone) = drop_at(&layout, x, a.y + CARD_H + GAP_Y / 2.0, "r").unwrap();
        assert_eq!(target, "a");
        assert_eq!(zone, DropZone::After);
        // b 下方的空白：算 b 的 After。
        let (target, zone) = drop_at(&layout, x, b.y + CARD_H + GAP_Y / 2.0, "r").unwrap();
        assert_eq!(target, "b");
        assert_eq!(zone, DropZone::After);
    }

    #[test]
    fn drop_at_can_exclude_the_dragged_subtree() {
        let layout = layout(&tree());
        let a = layout.nodes.iter().find(|n| n.id == "a").unwrap();
        let x = a.x + 10.0;
        assert!(
            drop_at_excluding(&layout, x, a.y + 2.0, |id| id == "a" || id == "a1").is_none(),
            "被拖子树的原地位置不算落点"
        );
        assert_eq!(drop_at(&layout, x, a.y + 2.0, "r").unwrap().0, "a");
    }

    #[test]
    fn empty_children_still_produce_one_node() {
        let layout = layout(&node("r", "根", vec![]));
        assert_eq!(layout.nodes.len(), 1);
        assert_eq!(layout.nodes[0].x, 0.0);
        assert_eq!(layout.nodes[0].y, 0.0);
    }
}
