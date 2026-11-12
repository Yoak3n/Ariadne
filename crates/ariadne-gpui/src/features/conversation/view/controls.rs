//! 会话视图的交互件：画布平移/缩放 / 审批决议条 / 底部输入区。
//! 拆自 view/mod.rs（超 500 行硬限）；子模块可见父模块私有字段，impl 同体。

use gpui::prelude::*;
use gpui::{
    div, px, ClickEvent, Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollEvent, Window,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};

use super::ConversationView;
use crate::pan::PanState;
use crate::theme;

impl ConversationView {
    /// 滚轮缩放：以光标为不动点（光标下的内容点缩放后仍在原处）。
    pub(crate) fn zoom_wheel(
        &mut self,
        ev: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = f32::from(ev.delta.pixel_delta(window.line_height()).y);
        let cursor = ev.position - self.viewport.bounds().origin;
        let (zoom, pan) = crate::pan::zoom_at(self.zoom, self.pan, cursor, delta);
        if zoom == self.zoom {
            return;
        }
        self.zoom = zoom;
        self.pan = pan;
        // 用户自己动过视野：不再自动适配（web `markUserMoved` 同口径）。
        self.user_moved = true;
        cx.stop_propagation();
        cx.notify();
    }

    /// 画布拖动平移：按下记起点与当前位移。
    pub(crate) fn pan_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.pan_drag = Some(PanState::begin(ev.position, self.pan));
        self.drag_moved = false;
        cx.notify();
    }

    /// 拖动中：画布位移跟手；拖动距离超过阈值就标记为「拖过」。
    pub(crate) fn pan_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = self.pan_drag else {
            return;
        };
        // 松手发生在画布外时收不到 mouse_up：这里按「左键是否还按着」兜底。
        if !ev.dragging() {
            self.pan_drag = None;
            cx.notify();
            return;
        }
        if drag.moved(ev.position) {
            self.drag_moved = true;
            self.user_moved = true;
        }
        self.pan = drag.apply(ev.position);
        cx.notify();
    }

    /// 松开左键：结束平移（`drag_moved` 留到下一次按下再清）。
    pub(crate) fn pan_up(&mut self, _: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.pan_drag.take().is_some() {
            cx.notify();
        }
    }

    /// 用户决议：回审批表解锁在途轮（一次只有一条展示；每条单独确认）。
    pub(super) fn approve(&mut self, allow: bool, cx: &mut Context<Self>) {
        if let (Some(broker), Some(prompt)) = (&self.broker, self.pending_approval.take()) {
            broker.resolve(&prompt.call_id, allow);
            cx.notify();
        }
    }

    /// 全权模式打开时，把当前挡着的那条也放行——否则用户点了开关还得再点一次「允许」。
    /// 提权 / 关机 / 起 shell 这类必须人工确认的（`always_ask`）不放。
    pub(crate) fn allow_pending_approval(&mut self, cx: &mut Context<Self>) {
        let allow = self
            .pending_approval
            .as_ref()
            .map(|prompt| !prompt.always_ask)
            .unwrap_or(false);
        if allow {
            self.approve(true, cx);
        }
    }

    /// 审批条：待确认命令 + 允许/拒绝。有 pending 时插在画布与输入区之间。
    pub(super) fn approval_bar(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let Some(prompt) = self.pending_approval.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        h_flex()
            .mx_3()
            .mb_2()
            .p_2()
            .gap_2()
            .rounded(px(theme::RADIUS_MD))
            .bg(pal.bg_raised)
            .border_1()
            .border_color(pal.warning)
            .flex_wrap()
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(200.))
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.warning)
                            .child(format!("需要确认：{}", prompt.reason)),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.fg)
                            .child(prompt.command.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_faint)
                            .child(format!("cwd {}", prompt.cwd)),
                    ),
            )
            .child(
                Button::new("approve-allow")
                    .label("允许")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.approve(true, cx);
                    })),
            )
            .child(
                Button::new("approve-deny")
                    .label("拒绝")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.approve(false, cx);
                    })),
            )
            .into_any_element()
    }

    /// 底部输入区：支线选择 chips + 输入框 + 发送。
    pub(super) fn composer(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();

        let chips = if self.branches.is_empty() {
            vec![div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .child("还没有支线——第一次发送会自动开出")
                .into_any_element()]
        } else {
            let mut chips: Vec<gpui::AnyElement> = self
                .branches
                .iter()
                .map(|b| {
                    let id = b.id.clone();
                    let selected = self.selected_branch.as_deref() == Some(b.id.as_str());
                    div()
                        .id(gpui::ElementId::Name(id.clone().into()))
                        .px_2()
                        .py_0p5()
                        .rounded(px(theme::RADIUS_SM))
                        .text_size(theme::fs(theme::FS_XS))
                        .cursor_pointer()
                        .when(selected, |d| d.bg(pal.accent).text_color(pal.bg))
                        .when(!selected, |d| {
                            d.bg(pal.bg_soft)
                                .text_color(pal.fg_dim)
                                .border_1()
                                .border_color(t.border)
                        })
                        .child(crate::features::conversation::snippet(&b.label, 10))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.select_branch(Some(id.clone()), cx);
                        }))
                        .into_any_element()
                })
                .collect();
            chips.push(
                div()
                    .id("new-branch")
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .text_size(theme::fs(theme::FS_XS))
                    .cursor_pointer()
                    .when(self.selected_branch.is_none(), |d| {
                        d.bg(pal.accent).text_color(pal.bg)
                    })
                    .when(self.selected_branch.is_some(), |d| {
                        d.bg(pal.bg_soft).text_color(pal.fg_dim)
                    })
                    .child("＋ 新支线")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.select_branch(None, cx);
                    }))
                    .into_any_element(),
            );
            chips
        };

        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(t.border)
            .flex_wrap()
            .children(chips)
            .child(Input::new(&self.input).flex_1().min_w(px(160.)))
            .child(
                Button::new("send")
                    .label("发送")
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.send(window, cx);
                    })),
            )
            .into_any_element()
    }
}
