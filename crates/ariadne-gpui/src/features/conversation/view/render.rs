//! 会话视图的渲染：画布头部（主推进 / 适应窗口）、动作失败条、画布、
//! 右栏（实时输出或轮详情）、输入区。
//!
//! 状态在 `state.rs`，一轮的收发在 `turn.rs`；这里只把这一帧拼出来。

use gpui::prelude::*;
use gpui::{div, px, relative, ClickEvent, Context, CursorStyle, DragMoveEvent, Render, Window};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _};

use super::live_pane;
use super::ConversationView;
use crate::features::conversation::canvas;
use crate::features::conversation::card_meta;
use crate::theme;

/// 右栏分隔条拖拽的载荷（只做标记，不带数据）。
struct PaneDrag;

/// 拖拽时跟随指针的占位（1px，视觉上不喧宾夺主）。
struct DragDot;

impl Render for DragDot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div().w(px(1.)).h(px(1.))
    }
}

impl Render for ConversationView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();
        // 树与窗口尺寸就绪后按包围盒适配一次（用户动过视野就不抢）。
        self.settle_view(window);
        self.follow_live_scroll(window);

        if let Some(err) = self.error.clone() {
            return v_flex()
                .size_full()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(pal.error)
                        .text_size(theme::fs(theme::FS_MD))
                        .child(err),
                )
                .into_any_element();
        }
        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取会话中…")
                .into_any_element();
        }

        let has_turns = self.has_turns();
        // 动作区放最左：右侧抽屉是覆盖式的、一盖到底，靠右的按钮点不到
        // （实测「下一节」被盖住）。标题只是背景信息，跟在后头即可。
        let header = h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .child(
                // 主线推进只在头部给一个入口（web 版树工具条 + 右栏主干底部各一个，
                // gpui 右栏是轮详情抽屉，主干入口就在画布头部）。
                Button::new("next-section")
                    .label(if has_turns {
                        "下一节"
                    } else {
                        "开始第一节课"
                    })
                    .primary()
                    .loading(self.busy)
                    .disabled(self.busy)
                    .tooltip(if has_turns {
                        "收束本节（含分支里的互动），按阅读序开讲下一节"
                    } else {
                        "从当前位置开讲第一节"
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.next_section(cx))),
            )
            .child(
                Button::new("fit-view")
                    .label("适应窗口")
                    .tooltip("按内容包围盒适配画布")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.fit_view(cx))),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .max_w(px(340.0))
                    .gap_0p5()
                    .child(
                        div().truncate().text_size(theme::fs(theme::FS_LG)).child(
                            self.domain
                                .as_ref()
                                .map(|d| d.title.clone())
                                .unwrap_or_default(),
                        ),
                    )
                    .child(
                        // 当前位置：第几章、哪一节（`第 1 章 · 环境与工具链 / 安装 Go…`）。
                        // 位置是学习的主轴，放标题下面而不是折进右侧统计里。
                        div()
                            .truncate()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(if self.position.label.is_some() {
                                pal.accent
                            } else {
                                pal.fg_faint
                            })
                            .child(
                                self.position
                                    .label
                                    .clone()
                                    .unwrap_or_else(|| "尚未开始".into()),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(format!(
                                "{} 轮 · {} 条支线",
                                self.layout.turns.len(),
                                self.layout.branches.len()
                            )),
                    ),
            )
            .child(div().flex_1());

        // 动作失败（已是最后一节 / 缺分章规格 / 开支线被拒）：内联一条，不顶掉画布。
        let notice = self.notice.clone().map(|text| {
            h_flex()
                .mx_3()
                .mb_2()
                .p_2()
                .gap_2()
                .items_center()
                .rounded(px(theme::RADIUS_MD))
                .bg(pal.bg_raised)
                .border_1()
                .border_color(pal.warning)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.warning)
                        .child(text),
                )
                .child(
                    div()
                        .id("notice-dismiss")
                        .px_2()
                        .cursor_pointer()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_dim)
                        .child("知道了")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.notice = None;
                            cx.notify();
                        })),
                )
        });

        let last_trunk = self.tree.as_ref().and_then(card_meta::last_trunk_turn);
        let trunk_failed = last_trunk.map(card_meta::turn_failed).unwrap_or(false);
        let retryable = last_trunk
            .filter(|_| !self.busy && trunk_failed)
            .map(|node| node.id.as_str());
        // 跟着实时输出时画布不把某张卡显示成选中（web 版 `liveVisible` 同口径）。
        let selected = if self.following_live() {
            None
        } else {
            self.selected_turn.as_deref()
        };
        let pending = canvas::PendingCard {
            branch: self.live.branch.as_deref(),
            live: &self.live,
            retrying: self.retrying.as_deref(),
        };
        let body = match self.tree.as_ref() {
            Some(tree) => canvas::render(
                tree,
                &self.layout,
                &pal,
                canvas::CanvasState {
                    selected,
                    hovered: self.hovered_card.as_deref(),
                    busy: self.busy,
                    retryable,
                    branchable: !trunk_failed,
                    pending: self.busy.then_some(pending),
                    chapters: &self.position.chapters,
                    viewport: canvas::Viewport {
                        pan: self.pan,
                        zoom: self.zoom,
                        handle: &self.viewport,
                    },
                    grabbing: self.pan_drag.is_some(),
                },
                cx,
            ),
            None => gpui::div().flex_1().into_any_element(),
        };
        let left = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .when_some(notice, |d, bar| d.child(bar))
            .child(body)
            .child(self.approval_bar(cx))
            .child(self.composer(cx));

        // 右栏：跟着实时输出时读「正在跑的那一轮」；翻看别的卡时读那张卡，
        // 并留一条「回到实时」的入口（生成在后台继续）。
        let right: gpui::AnyElement = if self.following_live() {
            live_pane::render(&self.live, &pal, &self.live_scroll)
        } else {
            let back = self.busy.then(|| {
                h_flex()
                    .mx_3()
                    .mt_2()
                    .p_2()
                    .gap_2()
                    .items_center()
                    .rounded(px(theme::RADIUS_MD))
                    .bg(pal.bg_raised)
                    .border_1()
                    .border_color(pal.line)
                    .child(live_pane::dot(&pal))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child("后台还在继续，你先看着这一张"),
                    )
                    .child(
                        div()
                            .id("back-to-live")
                            .px_2()
                            .py_0p5()
                            .rounded(px(theme::RADIUS_SM))
                            .border_1()
                            .border_color(pal.line)
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.accent)
                            .cursor_pointer()
                            .hover(|d| d.bg(pal.bg_hover))
                            .child("回到实时")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.follow_live(cx);
                            })),
                    )
            });
            v_flex()
                .size_full()
                .when_some(back, |d, bar| d.child(bar))
                // flex_1 + min_h_0：详情自己的滚动区要落在条子下面，而不是整列高度。
                .child(div().flex_1().min_h_0().child(self.detail.clone()))
                .into_any_element()
        };

        // 会话视图 = 画布/输入（左）+ 实时输出或轮详情（右）。
        // 右栏不是「资料」抽屉：不可关闭、不盖住画布，宽度由分隔条拖。
        h_flex()
            .id("conversation-root")
            .size_full()
            .min_h_0()
            .on_drag_move::<PaneDrag>(cx.listener(|this, e: &DragMoveEvent<PaneDrag>, _, cx| {
                let width = f32::from(e.bounds.size.width);
                if width <= 0.0 {
                    return;
                }
                let ratio = (f32::from(e.bounds.right()) - f32::from(e.event.position.x)) / width;
                this.set_pane_ratio(ratio, cx);
            }))
            .child(left)
            .child(
                div()
                    .id("conversation-split")
                    .w(px(5.0))
                    .h_full()
                    .flex_shrink_0()
                    .bg(t.border)
                    .cursor(CursorStyle::ResizeLeftRight)
                    .hover(|d| d.bg(pal.accent))
                    .on_drag(PaneDrag, |_, _, _, cx| cx.new(|_| DragDot)),
            )
            .child(
                v_flex()
                    .h_full()
                    .flex_shrink_0()
                    .w(relative(self.pane_ratio))
                    .child(right),
            )
            .into_any_element()
    }
}
