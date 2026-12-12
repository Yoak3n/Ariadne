//! 会话视图的底部输入区：引用块 / 排队 / 支线 chips / 输入框 / 发送·停止。
//!
//! 引用块在 `composer::references`，排队行在 `composer::queue`，本文件只留主布局与输入行。
//!
//! 从 `controls.rs` 拆出（超 300 行软限）；pan / approval 仍在 `controls.rs`。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};

use crate::features::conversation::ConversationView;
use crate::theme;

impl ConversationView {
    /// 底部输入区：引用块 → 引用面板 → 排队 → 支线 + 输入 + 发送/停止。
    pub(crate) fn composer(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();
        let mut root = v_flex()
            .px_3()
            .py_2()
            .gap_1()
            .border_t_1()
            .border_color(t.border);
        if !self.references.is_empty() {
            root = root.child(self.reference_chips(&pal, cx));
        }
        if self.reference_menu_open {
            root = root.child(self.reference_menu(&pal, cx));
        }
        if !self.queue.is_empty() {
            root = root.child(self.queue_row(&pal, cx));
        }
        root.child(self.input_row(&pal, cx)).into_any_element()
    }

    /// 支线 chips + 输入框 + 引用入口 + 发送/排队/停止。
    fn input_row(&mut self, pal: &theme::Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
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
            .gap_2()
            .items_center()
            .flex_wrap()
            .children(chips)
            .child(
                div()
                    .id("toggle-reference-menu")
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .cursor_pointer()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(if self.reference_menu_open {
                        pal.accent
                    } else {
                        pal.fg_dim
                    })
                    .border_1()
                    .border_color(t.border)
                    .child("＋ 引用")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.reference_menu_open = !this.reference_menu_open;
                        this.reference_error = None;
                        cx.notify();
                    })),
            )
            .child(Input::new(&self.input).flex_1().min_w(px(160.)))
            .when(self.busy, |d| {
                d.child(
                    Button::new("enqueue")
                        .label("排队发送")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.send(window, cx);
                        })),
                )
                .child(Button::new("stop").label("停止").on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.stop(cx);
                    },
                )))
            })
            .when(!self.busy, |d| {
                d.child(Button::new("send").label("发送").on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        this.send(window, cx);
                    },
                )))
            })
            .into_any_element()
    }

    /// 停止当前这一轮；队列同时暂停，避免「按下停止却把排队的下一条冲出去」。
    fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            return;
        }
        self.stop_requested = true;
        self.queue.pause();
        if let Some(tx) = &self.cancel {
            let _ = tx.send(true);
        }
        self.notice = Some("正在停止…".into());
        cx.notify();
    }
}
