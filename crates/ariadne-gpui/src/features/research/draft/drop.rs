//! 拖拽落点的纯逻辑：按落点挪一次树，以及试算落点偏移。
//!
//! 画布落库与落点预览共用 `apply_move`，避免「预览的位置」和「真正落下的位置」
//! 各算一套。`offset` 用同一份 `layout` 求被拖节点相对目标卡片的最终偏移。

use super::layout::layout;
#[cfg(test)]
use super::layout::{CARD_H, CARD_W, GAP_X, GAP_Y};
use super::{DraftTree, DropZone};

/// 按落点把节点挪一次（不落库）。
///
/// 子节点直接挂过去；前/后先跨父再排到目标前面 / 目标子树之后。
pub(crate) fn apply_move(
    tree: &mut DraftTree,
    id: &str,
    target: &str,
    zone: DropZone,
) -> Result<(), String> {
    if zone == DropZone::Child {
        return tree.reparent(id, target);
    }
    let target_parent = tree
        .parent_of(target)
        .map(|node| node.id.clone())
        .ok_or_else(|| "落点没有父节点".to_string())?;
    let before = if zone == DropZone::Before {
        Some(target.to_string())
    } else {
        tree.next_sibling(target)
    };
    if before.as_deref() == Some(id) {
        return Ok(());
    }
    if tree.parent_of(id).map(|node| node.id.as_str()) != Some(target_parent.as_str()) {
        tree.reparent(id, &target_parent)?;
    }
    match before {
        Some(before) => tree.move_before(id, &before),
        None => tree.move_to_end(id),
    }
}

/// 试算落点：按落点挪一次后，被拖节点相对目标卡片的最终偏移（内容坐标）。
///
/// 非法落点（成环 / 超深 / 目标没有父节点）返回 `None`——画布据此不亮落点。
pub(crate) fn offset(
    tree: &DraftTree,
    id: &str,
    target: &str,
    zone: DropZone,
) -> Option<(f32, f32)> {
    let mut trial = tree.clone();
    apply_move(&mut trial, id, target, zone).ok()?;
    let placed = layout(&trial.root);
    let node = placed.nodes.iter().find(|node| node.id == id)?;
    let target = placed.nodes.iter().find(|node| node.id == target)?;
    Some((node.x - target.x, node.y - target.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> DraftTree {
        DraftTree::from_title("课程").expect("title ok")
    }

    #[test]
    fn child_move_lands_one_column_right() {
        let mut tree = tree();
        let root = tree.root.id.clone();
        let a = tree.add_child(&root, "甲").unwrap();
        let _a1 = tree.add_child(&a, "甲一").unwrap();
        let b = tree.add_child(&root, "乙").unwrap();

        let (dx, dy) = offset(&tree, &b, &a, DropZone::Child).unwrap();
        assert_eq!(dx, CARD_W + GAP_X);
        assert!(dy > 0.0);
        apply_move(&mut tree, &b, &a, DropZone::Child).unwrap();
        assert_eq!(tree.parent_of(&b).unwrap().id, a);
    }

    #[test]
    fn chapter_can_move_after_a_section_of_another_chapter() {
        let mut tree = tree();
        let root = tree.root.id.clone();
        let a = tree.add_child(&root, "章A").unwrap();
        let _a1 = tree.add_child(&a, "节A1").unwrap();
        let b = tree.add_child(&root, "章B").unwrap();
        let b1 = tree.add_child(&b, "节B1").unwrap();
        let _b2 = tree.add_child(&b, "节B2").unwrap();

        assert!(
            offset(&tree, &a, &b1, DropZone::After).is_some(),
            "章A（只带节）放到节B1 后应当允许"
        );
    }

    #[test]
    fn chapter_can_nest_under_a_section() {
        let mut tree = tree();
        let root = tree.root.id.clone();
        let a = tree.add_child(&root, "章A").unwrap();
        let _a1 = tree.add_child(&a, "节A1").unwrap();
        let b = tree.add_child(&root, "章B").unwrap();
        let b1 = tree.add_child(&b, "节B1").unwrap();

        assert!(
            offset(&tree, &a, &b1, DropZone::Child).is_some(),
            "章A（带节）挂到节B1 下 = 第 5 层，应当允许"
        );
    }

    #[test]
    fn chapter_with_items_cannot_nest_under_a_section() {
        let mut tree = tree();
        let root = tree.root.id.clone();
        let a = tree.add_child(&root, "章A").unwrap();
        let a1 = tree.add_child(&a, "节A1").unwrap();
        let _item = tree.add_child(&a1, "条目").unwrap();
        let b = tree.add_child(&root, "章B").unwrap();
        let b1 = tree.add_child(&b, "节B1").unwrap();

        assert!(
            offset(&tree, &a, &b1, DropZone::Child).is_none(),
            "章A 已带到条目（三层），再挂到节B1 下就是六层，超上限"
        );
    }

    #[test]
    fn illegal_child_move_has_no_offset() {
        let mut tree = tree();
        let root = tree.root.id.clone();
        let parent = tree.add_child(&root, "父").unwrap();
        let child = tree.add_child(&parent, "子").unwrap();
        assert!(offset(&tree, &parent, &child, DropZone::Child).is_none());
        assert!(apply_move(&mut tree, &parent, &child, DropZone::Child).is_err());
    }

    #[test]
    fn offset_uses_the_same_geometry_as_layout() {
        let mut tree = tree();
        let root = tree.root.id.clone();
        let a = tree.add_child(&root, "甲").unwrap();
        let b = tree.add_child(&root, "乙").unwrap();
        let (dx, dy) = offset(&tree, &b, &a, DropZone::Before).unwrap();
        assert_eq!(dx, 0.0);
        assert_eq!(dy, -(CARD_H + GAP_Y));
    }
}
