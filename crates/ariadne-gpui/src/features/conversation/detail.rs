//! 轮详情：会话视图**常驻右栏**里的主阅读面——用户那句全文 + 回复全文（Markdown 渲染）
//! + 过程步明细（思考与工具往返）。点卡由会话视图直接喂节点；它不是可关闭的抽屉。
//!
//! 右栏属于会话视图本身（与 web 版 ThreadPane 同位），不跟「资料」覆盖抽屉共用开关。

use ariadne_pipeline::chat::tree::SessionNode;
use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Point, Render, ScrollHandle};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use crate::features::conversation::card_meta::duration_text;
use crate::theme;

pub(crate) struct TurnDetail {
    node: Option<SessionNode>,
    /// 过程明细默认折叠：轮末要读正文，思考与工具往返只留一行入口，
    /// 点开才铺明细（与 web 版「过程」折叠行同一口径）。
    process_open: bool,
    /// 换一张卡要回到顶部（常驻右栏不会重建成新实体，滚动位置得自己归零）。
    scroll: ScrollHandle,
}

impl TurnDetail {
    pub(crate) fn new() -> Self {
        Self {
            node: None,
            process_open: false,
            scroll: ScrollHandle::new(),
        }
    }

    /// 换一张卡：更新内容、收起过程明细、回到顶部。
    pub(crate) fn load(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        self.node = Some(node);
        // 每张卡重新从折叠态开始，不继承上一轮的展开状态。
        self.process_open = false;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// 树重载后的静默刷新：同一张卡的内容变了才更新（生成中补全 / 失败改完成），
    /// 不打断用户的折叠状态与滚动位置。
    pub(crate) fn refresh(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        if self.node.as_ref() != Some(&node) {
            self.node = Some(node);
            cx.notify();
        }
    }

    /// 清空（切课 / 选中的卡没了）。
    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        if self.node.take().is_some() {
            self.process_open = false;
            self.scroll.set_offset(Point::default());
            cx.notify();
        }
    }

    fn toggle_process(&mut self, cx: &mut Context<Self>) {
        self.process_open = !self.process_open;
        cx.notify();
    }
}

/// 分区标题（用户 / 回复）：细边框角标 + 右侧细线——这是版面结构，不是授课正文。
/// 实时面（`view/live_pane.rs`）也用同一份，免得两处各画一个「小标题」。
pub(crate) fn section(title: &str, pal: &theme::Palette) -> gpui::Div {
    h_flex()
        .items_center()
        .gap_2()
        .pt_4()
        .pb_2()
        .child(badge(title, pal))
        .child(div().flex_1().h(px(1.)).bg(pal.line))
}

/// 结构角标：小字号 + 边框，和正文拉开层级（过程折叠头沿用同一外观）。
fn badge(title: &str, pal: &theme::Palette) -> gpui::Div {
    div()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(pal.line)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.fg_dim)
        .child(title.to_string())
}

impl Render for TurnDetail {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let Some(node) = self.node.as_ref() else {
            return div()
                .size_full()
                .p_3()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg_dim)
                .child("点一张卡看这一轮的全文与过程")
                .into_any_element();
        };

        v_flex()
            .id("turn-detail-body")
            .size_full()
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .p_3()
            .gap_1()
            .child(
                // 头部：轮号 · 耗时 · 结束原因
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.accent)
                            .child(format!(
                                "#{}",
                                node.turn.map(|t| t.to_string()).unwrap_or_default()
                            )),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(node.duration_ms.map(duration_text).unwrap_or_default()),
                    )
                    .when_some(node.end.clone(), |d, end| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(end),
                        )
                    }),
            )
            .when_some(node.user.clone(), |d, user| {
                d.child(section("用户", &pal)).child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_LOOSE))
                        .child(user),
                )
            })
            .when_some(node.reply.clone(), |d, reply| {
                d.child(section("回复", &pal)).child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_LOOSE))
                        .child(TextView::markdown("turn-reply", reply)),
                )
            })
            .when(!node.steps.is_empty(), |d| {
                let tools: usize = node.steps.iter().map(|step| step.calls.len()).sum();
                let summary = if tools > 0 {
                    format!("{} 步 · {} 次工具", node.steps.len(), tools)
                } else {
                    format!("{} 步", node.steps.len())
                };
                let open = self.process_open;
                d.child(
                    // 默认折叠：一行入口，点开才铺明细（思考 / 工具往返）。
                    // 外观按「控件」画（边框 + 底色），不是正文小标题。
                    h_flex()
                        .id("toggle-process")
                        .items_center()
                        .gap_2()
                        .mt_4()
                        .mb_1()
                        .px_2()
                        .py_1()
                        .rounded(px(theme::RADIUS_SM))
                        .border_1()
                        .border_color(pal.line)
                        .bg(pal.bg)
                        .cursor_pointer()
                        .hover(|d| d.border_color(pal.accent))
                        .child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(if open { "▾" } else { "▸" }),
                        )
                        .child(
                            div()
                                .text_size(theme::fs(theme::FS_SM))
                                .text_color(pal.fg_dim)
                                .child("过程"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(summary),
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_process(cx)),
                        ),
                )
                .when(open, |d| {
                    // 展开的是过程日志（思考 / 工具往返）：独立内凹面，别混进授课正文。
                    d.child(
                        v_flex()
                            .mt_1()
                            .p_2()
                            .gap_0p5()
                            .rounded(px(theme::RADIUS_SM))
                            .border_1()
                            .border_color(pal.line)
                            .bg(pal.bg)
                            .children(node.steps.iter().map(|step| {
                                v_flex()
                                    .pt_2()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_size(theme::fs(theme::FS_XS))
                                            .text_color(pal.fg_faint)
                                            .child(format!("step {}", step.step)),
                                    )
                                    .when_some(step.thinking.clone(), |d, thinking| {
                                        d.child(
                                            div()
                                                .text_size(theme::fs(theme::FS_SM))
                                                .text_color(pal.fg_dim)
                                                .line_height(gpui::relative(theme::LH_BASE))
                                                .child(thinking),
                                        )
                                    })
                                    .children(step.calls.iter().map(|call| {
                                        v_flex()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_size(theme::fs(theme::FS_SM))
                                                    .text_color(pal.info)
                                                    .child(format!("工具 {}", call.name)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme::fs(theme::FS_XS))
                                                    .text_color(pal.fg_faint)
                                                    .child(store_snip(&call.arguments, 160)),
                                            )
                                            .when_some(call.result.clone(), |d, result| {
                                                d.child(
                                                    div()
                                                        .text_size(theme::fs(theme::FS_XS))
                                                        .text_color(if call.error {
                                                            pal.error
                                                        } else {
                                                            pal.fg_dim
                                                        })
                                                        .child(store_snip(&result, 160)),
                                                )
                                            })
                                    }))
                            })),
                    )
                })
            })
            .into_any_element()
    }
}

/// 工具参数/结果限长（详情面比卡片宽松，但仍限）。
fn store_snip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max).collect::<String>())
}
