//! 画布拖拽：官方 drag 协议的一层薄封装。
//!
//! 卡片用 `on_drag` 提供载荷与预览；画布用 `on_drag_move` 把光标换算成内容坐标，
//! 调纯函数 `draft::layout::drop_at_excluding` 得到落点（前/后/子）；`on_drop` 才真正改树。
//! 协议负责拖拽会话与预览跟手，我们只负责「落在哪个卡片的哪一段」与预览里的子树快照。

use gpui::Context;

use super::super::ResearchView;
use crate::features::research::draft::{
    apply_move, layout, subtree_preview, DropZone, SubtreePreview,
};
use crate::store;

/// 拖拽载荷：被拖节点 id（预览快照在起拖时按当前布局现算）。
#[derive(Clone)]
pub(super) struct FrameworkDrag {
    /// 被拖的节点 id。
    pub node_id: String,
}

impl ResearchView {
    /// 起拖：按当前布局裁出整棵子树的预览，并把被拖子树从画布原位隐藏。
    pub(super) fn begin_drag(&mut self, node_id: &str) -> Option<SubtreePreview> {
        let Some(draft) = self.draft.as_ref() else {
            self.drag_hidden.clear();
            return None;
        };
        let layout = layout(&draft.root);
        let Some(preview) = subtree_preview(&layout, &draft.root, node_id) else {
            self.drag_hidden.clear();
            return None;
        };
        self.drag_hidden = std::iter::once(node_id.to_string())
            .chain(preview.ghosts.iter().map(|ghost| ghost.id.clone()))
            .collect();
        self.drop_target = None;
        Some(preview)
    }

    /// 把 `on_drop` 拿到的载荷落到草稿/数据库；落点由 `on_drag_move` 预先算好。
    pub(super) fn apply_drop(
        &mut self,
        node_id: String,
        target: String,
        mut zone: DropZone,
        cx: &mut Context<Self>,
    ) {
        self.drop_target = None;
        let Some(root_id) = self.draft.as_ref().map(|draft| draft.root.id.clone()) else {
            return;
        };
        if target == root_id && zone != DropZone::Child {
            zone = DropZone::Child;
        }

        // 前/后落点先取父节点与后继：数据库路径与「原地不动」判断都要用。
        let mut target_parent = None;
        let mut before = None;
        if zone != DropZone::Child {
            let draft = self.draft.as_ref().expect("draft checked");
            let Some(parent) = draft.parent_of(&target).map(|node| node.id.clone()) else {
                self.draft_error = Some("落点没有父节点".to_string());
                cx.notify();
                return;
            };
            target_parent = Some(parent);
            before = if zone == DropZone::Before {
                Some(target.clone())
            } else {
                draft.next_sibling(&target)
            };
            if before.as_deref() == Some(node_id.as_str()) {
                cx.notify();
                return;
            }
        }

        if self.draft_editable {
            if let Some(draft) = self.draft.as_mut() {
                match apply_move(draft, &node_id, &target, zone) {
                    Ok(()) => {
                        self.selected = Some(node_id.clone());
                        self.draft_error = None;
                    }
                    Err(error) => self.draft_error = Some(error),
                }
            }
            self.persist_draft(cx);
            cx.notify();
            return;
        }

        // 数据库课程：工作台只读，直接改库。
        let db_path = store::state_db_path();
        if let Some(parent) = target_parent {
            self.run_db_edit(
                move || {
                    store::move_node(&db_path, &node_id, &parent, before.as_deref()).map(|_| None)
                },
                cx,
            );
        } else {
            let parent = target.clone();
            self.run_db_edit(
                move || store::reparent_node(&db_path, &node_id, Some(&parent)).map(|_| None),
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::prelude::*;
    use gpui::{
        div, point, px, size, AppContext, Context, DragMoveEvent, Empty, Modifiers, MouseButton,
        Render, TestAppContext, VisualTestContext, Window,
    };

    struct Probe {
        dropped: Rc<RefCell<Option<String>>>,
        moved: Rc<RefCell<Option<gpui::Point<gpui::Pixels>>>>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let dropped = self.dropped.clone();
            let moved = self.moved.clone();
            div()
                .size_full()
                .relative()
                .on_drop(move |value: &String, _, _| {
                    *dropped.borrow_mut() = Some(value.clone());
                })
                .on_drag_move(move |event: &DragMoveEvent<String>, _, _| {
                    *moved.borrow_mut() = Some(event.event.position);
                })
                .child(
                    div()
                        .id("drag-card")
                        .absolute()
                        .left(px(50.0))
                        .top(px(50.0))
                        .w(px(100.0))
                        .h(px(50.0))
                        .bg(gpui::black())
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_drag("payload".to_string(), |_, _, _, cx| cx.new(|_| Empty)),
                )
        }
    }

    /// 验证「父元素的 on_drop 在指针位于子元素上时仍会被派发」，
    /// 以及 `on_drag_move` 能给到拖拽中的位置——画布拖拽依赖这两点。
    #[gpui::test]
    fn parent_drop_and_drag_move_fire_over_a_child(cx: &mut TestAppContext) {
        let dropped = Rc::new(RefCell::new(None));
        let moved = Rc::new(RefCell::new(None));
        let probe = Probe {
            dropped: dropped.clone(),
            moved: moved.clone(),
        };
        let handle = cx.open_window(size(px(200.0), px(200.0)), move |_, _| probe);
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        cx.simulate_mouse_down(
            point(px(75.0), px(75.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            point(px(95.0), px(95.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            point(px(100.0), px(100.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_up(
            point(px(95.0), px(95.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.run_until_parked();

        assert_eq!(dropped.borrow().as_deref(), Some("payload"));
        assert!(moved.borrow().is_some(), "on_drag_move 应收到位置");
    }
}
