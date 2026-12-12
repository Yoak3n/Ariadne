//! 拖拽预览快照：被拖节点子树相对被拖卡片的位置（纯逻辑，可单测）。
//!
//! 画布用它在拖拽期间画整棵子树：位置来自 `layout`，相对被拖卡片左上角；
//! 渲染层只管乘缩放和做「收归」动画。

use super::layout::{Layout, CARD_H, CARD_W};
use super::DraftNode;

/// 预览里的一个后代节点。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreviewGhost {
    /// 节点 id（原位隐藏、落点排除都用它）。
    pub id: String,
    /// 显示名。
    pub label: String,
    /// 相对被拖卡片左上角的内容坐标 x。
    pub dx: f32,
    /// 相对被拖卡片左上角的内容坐标 y。
    pub dy: f32,
}

/// 被拖子树的预览快照。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SubtreePreview {
    /// 被拖节点自己的标签。
    pub label: String,
    /// 后代节点（前序）。
    pub ghosts: Vec<PreviewGhost>,
    /// 子树内连线：父下标（`None` = 被拖节点自己）+ 子下标。
    pub links: Vec<(Option<usize>, usize)>,
    /// 正方向包围宽（预览根容器尺寸）。
    pub width: f32,
    /// 正方向包围高。
    pub height: f32,
}

/// 从整棵树布局里裁出 `id` 的子树快照；找不到返回 `None`。
pub(crate) fn subtree_preview(
    layout: &Layout,
    root: &DraftNode,
    id: &str,
) -> Option<SubtreePreview> {
    let dragged = layout.nodes.iter().find(|node| node.id == id)?;
    let target = super::find(root, id)?;
    let mut preview = SubtreePreview {
        label: target.label.clone(),
        ghosts: Vec::new(),
        links: Vec::new(),
        width: CARD_W,
        height: CARD_H,
    };
    walk(layout, target, dragged.x, dragged.y, None, &mut preview);
    Some(preview)
}

fn walk(
    layout: &Layout,
    node: &DraftNode,
    origin_x: f32,
    origin_y: f32,
    parent: Option<usize>,
    preview: &mut SubtreePreview,
) {
    for child in &node.children {
        let Some(placed) = layout.nodes.iter().find(|placed| placed.id == child.id) else {
            continue;
        };
        let index = preview.ghosts.len();
        let dx = placed.x - origin_x;
        let dy = placed.y - origin_y;
        preview.ghosts.push(PreviewGhost {
            id: child.id.clone(),
            label: child.label.clone(),
            dx,
            dy,
        });
        preview.links.push((parent, index));
        preview.width = preview.width.max(dx + CARD_W);
        preview.height = preview.height.max(dy + CARD_H);
        walk(layout, child, origin_x, origin_y, Some(index), preview);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::research::draft::layout;
    use crate::features::research::draft::layout::GAP_X;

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
    fn subtree_preview_is_relative_to_the_dragged_node() {
        let root = tree();
        let placed = layout(&root);
        let preview = subtree_preview(&placed, &root, "a").expect("a exists");
        assert_eq!(preview.label, "章一");
        assert_eq!(preview.ghosts.len(), 1);
        let ghost = &preview.ghosts[0];
        assert_eq!(ghost.id, "a1");
        assert_eq!(ghost.dx, CARD_W + GAP_X, "子节点在右一列");
        assert_eq!(ghost.dy, 0.0, "单子节点与父同高");
        assert_eq!(preview.links, vec![(None, 0)]);
        assert_eq!(preview.width, CARD_W * 2.0 + GAP_X);
        assert_eq!(preview.height, CARD_H);
    }

    #[test]
    fn subtree_preview_keeps_nested_links_and_bounds() {
        let root = tree();
        let placed = layout(&root);
        let preview = subtree_preview(&placed, &root, "r").expect("r exists");
        assert_eq!(preview.ghosts.len(), 3);
        assert_eq!(preview.links, vec![(None, 0), (Some(0), 1), (None, 2)]);
        let a1 = preview
            .ghosts
            .iter()
            .find(|ghost| ghost.id == "a1")
            .unwrap();
        assert!(a1.dy < 0.0, "第一个叶子在根的上方");
        let b = preview.ghosts.iter().find(|ghost| ghost.id == "b").unwrap();
        assert!(b.dy > 0.0, "第二个分支在下方");
        assert_eq!(a1.dy, -b.dy, "根在首尾叶子中间");
    }

    #[test]
    fn subtree_preview_missing_id_is_none() {
        let root = tree();
        let placed = layout(&root);
        assert!(subtree_preview(&placed, &root, "missing").is_none());
    }
}
