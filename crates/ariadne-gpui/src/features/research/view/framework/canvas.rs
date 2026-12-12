//! 画布渲染：连线、卡片、内联改名；拖拽走官方协议的薄封装。

use gpui::prelude::*;
use gpui::{
    div, px, AnyElement, AppContext, ClickEvent, Context, DragMoveEvent, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ScrollEvent, Window,
};
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, ActiveTheme as _};

use super::super::{DropTarget, ResearchView};
use super::drag::FrameworkDrag;
use super::indicator::{drop_indicator, preview_link};
use super::links::connectors;
use super::preview::{next_animation_id, DragGhostView};
use crate::features::research::draft::{
    drop_at_excluding, drop_offset, layout as draft_layout, DropZone, Layout, CARD_H, CARD_W,
};
use crate::pan::PanState;
use crate::theme;

impl ResearchView {
    pub(super) fn canvas(
        &mut self,
        layout: Layout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        self.fit_canvas(cx);
        // 拖拽结束（松手/取消）后把原位隐藏的子树放回来。
        if !self.drag_hidden.is_empty() && !cx.has_active_drag() {
            self.drag_hidden.clear();
        }
        let hidden: std::collections::HashSet<&str> =
            self.drag_hidden.iter().map(String::as_str).collect();
        let zoom = self.zoom;
        let pan = self.pan;
        let editable = self.draft.is_some() && !self.busy() && self.completion.is_none();
        let selected = self.selected.clone();
        let rename = self.rename.clone();
        let root_id = self
            .draft
            .as_ref()
            .map(|draft| draft.root.id.clone())
            .unwrap_or_default();
        let weak = cx.weak_entity();

        // 线层：父右缘 → 子左缘的三次曲线。
        let links = self
            .draft
            .as_ref()
            .map(|draft| draft_layout(&draft.root))
            .map(|layout| layout.links)
            .unwrap_or_default();
        let positions: std::collections::HashMap<String, (f32, f32)> = layout
            .nodes
            .iter()
            .map(|node| (node.id.clone(), (node.x, node.y)))
            .collect();
        let link_data: Vec<(f32, f32, f32, f32)> = links
            .iter()
            .filter(|(parent, child)| {
                !hidden.contains(parent.as_str()) && !hidden.contains(child.as_str())
            })
            .filter_map(|(parent, child)| {
                let (px0, py0) = *positions.get(parent)?;
                let (cx0, cy0) = *positions.get(child)?;
                Some((px0 + CARD_W, py0 + CARD_H / 2.0, cx0, cy0 + CARD_H / 2.0))
            })
            .collect();
        let drop_target = self.drop_target.clone();
        let preview = drop_target
            .as_ref()
            .and_then(|drop| preview_link(drop, &positions));
        let connectors = connectors(link_data, preview, zoom, pan, pal);

        let cards = layout
            .nodes
            .iter()
            .filter(|node| !hidden.contains(node.id.as_str()))
            .map(|node| {
                let id = node.id.clone();
                let is_selected = selected.as_deref() == Some(id.as_str());
                let is_renaming = rename.as_deref() == Some(id.as_str());
                let is_drop = drop_target.as_ref().is_some_and(|drop| drop.target == id);
                let is_child_drop = drop_target
                    .as_ref()
                    .is_some_and(|drop| drop.target == id && drop.zone == DropZone::Child);
                let left = pan.x + px(node.x * zoom);
                let top = pan.y + px(node.y * zoom);
                let font = (theme::FS_SM * zoom).max(10.0);
                let mut card = div()
                    .id(gpui::ElementId::Name(format!("framework-node-{id}").into()))
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(px(CARD_W * zoom))
                    .min_h(px(CARD_H * zoom))
                    .px_2()
                    .py_1()
                    .rounded(px(theme::RADIUS_MD))
                    .bg(if is_child_drop {
                        pal.info.opacity(0.12)
                    } else if is_selected {
                        pal.bg_raised
                    } else {
                        pal.bg_soft
                    })
                    .border_1()
                    .border_color(if is_drop {
                        pal.info
                    } else if is_selected {
                        pal.accent
                    } else {
                        pal.line
                    })
                    .text_size(px(font))
                    .text_color(pal.fg)
                    .cursor_pointer()
                    .child(if is_renaming {
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(Input::new(&self.rename_input).flex_1().min_w(px(80.0)))
                            .child(
                                div()
                                    .id("framework-rename-ok")
                                    .cursor_pointer()
                                    .text_color(pal.ok)
                                    .child("✓")
                                    .on_click(cx.listener(|this, _, _, cx| this.commit_rename(cx))),
                            )
                            .child(
                                div()
                                    .id("framework-rename-cancel")
                                    .cursor_pointer()
                                    .text_color(pal.error)
                                    .child("✕")
                                    .on_click(cx.listener(|this, _, _, cx| this.cancel_rename(cx))),
                            )
                            .into_any_element()
                    } else {
                        div().child(node.label.clone()).into_any_element()
                    });
                if is_child_drop {
                    card = card.border_2();
                }
                let drag_id = id.clone();
                let drag_enabled = editable && !is_renaming && id != root_id;
                card = card.on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
                );
                // 官方 drag 协议：载荷 + 预览视图；落点由画布的 on_drag_move 维护。
                if drag_enabled {
                    let weak = weak.clone();
                    card = card.on_drag(
                        FrameworkDrag { node_id: drag_id },
                        move |value: &FrameworkDrag, offset, _window, cx| {
                            let started = weak.update(cx, |this, cx| {
                                let preview = this.begin_drag(&value.node_id);
                                let zoom = this.zoom;
                                cx.notify();
                                (preview, zoom)
                            });
                            let (preview, zoom) = started.unwrap_or((None, 1.0));
                            cx.new(|_| DragGhostView {
                                preview,
                                zoom,
                                cursor: offset,
                                animation: next_animation_id(),
                            })
                        },
                    );
                }
                card = card.on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    if ev.click_count() >= 2 && editable {
                        this.begin_rename(id.clone(), window, cx);
                    } else {
                        this.select_node(id.clone(), cx);
                    }
                }));
                card
            });

        // 落点预览：前/后画插入线，子节点画虚线槽位。
        let indicator = drop_target
            .as_ref()
            .and_then(|drop| drop_indicator(drop, &positions, pan, zoom, pal));

        div()
            .id("framework-canvas")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .track_scroll(&self.canvas_handle)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.drop_target = None;
                    this.pan_drag = Some(PanState::begin(ev.position, this.pan));
                    if this.move_mode.take().is_some() {
                        cx.notify();
                        return;
                    }
                    this.selected = None;
                    this.confirm_delete = None;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                let Some(drag) = this.pan_drag else {
                    return;
                };
                if !ev.dragging() {
                    this.pan_drag = None;
                    cx.notify();
                    return;
                }
                this.pan = drag.apply(ev.position);
                cx.notify();
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.pan_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<FrameworkDrag>, _, cx| {
                    // 画布内容坐标 = (光标 − 画布原点 − 平移) / 缩放。
                    let pos = event.event.position - event.bounds.origin;
                    let x = (f32::from(pos.x) - f32::from(this.pan.x)) / this.zoom;
                    let y = (f32::from(pos.y) - f32::from(this.pan.y)) / this.zoom;
                    let drag = event.drag(cx);
                    let target = this.draft.as_ref().and_then(|draft| {
                        let layout = draft_layout(&draft.root);
                        let (target, mut zone) = drop_at_excluding(&layout, x, y, |id| {
                            id == drag.node_id || this.drag_hidden.iter().any(|hidden| hidden == id)
                        })?;
                        if target == draft.root.id && zone != DropZone::Child {
                            zone = DropZone::Child;
                        }
                        let parent = if zone == DropZone::Child {
                            target.clone()
                        } else {
                            draft.parent_of(&target).map(|node| node.id.clone())?
                        };
                        // 试算一次：非法落点（成环 / 超深）不亮，偏移给落点预览用。
                        let offset = drop_offset(draft, &drag.node_id, &target, zone)?;
                        Some(DropTarget {
                            target,
                            parent,
                            zone,
                            offset,
                        })
                    });
                    this.drop_target = target;
                    cx.notify();
                }),
            )
            .on_drop(cx.listener(|this, drag: &FrameworkDrag, _, cx| {
                this.drag_hidden.clear();
                let Some(drop) = this.drop_target.take() else {
                    cx.notify();
                    return;
                };
                this.apply_drop(drag.node_id.clone(), drop.target, drop.zone, cx);
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                let delta = f32::from(ev.delta.pixel_delta(window.line_height()).y);
                let cursor = ev.position - this.canvas_handle.bounds().origin;
                let (zoom, pan) = crate::pan::zoom_at(this.zoom, this.pan, cursor, delta);
                if zoom != this.zoom {
                    this.zoom = zoom;
                    this.pan = pan;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(connectors)
            .children(cards)
            .when_some(indicator, |this, indicator| this.child(indicator))
            .into_any_element()
    }
}
