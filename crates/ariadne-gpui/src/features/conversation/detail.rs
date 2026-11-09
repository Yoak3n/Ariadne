//! 轮详情：右侧抽屉里的**主阅读面**——用户那句全文 + 回复全文（Markdown 渲染）
//! + 过程步明细（思考与工具往返）。点卡发事件，壳切抽屉并喂节点。

use ariadne_pipeline::chat::tree::SessionNode;
use gpui::prelude::*;
use gpui::{div, Context, Render};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{v_flex, ActiveTheme as _};

use crate::theme;

/// 卡片点选（会话视图发给壳；壳切抽屉到轮详情）。
#[derive(Debug, Clone)]
pub(crate) struct TurnSelected {
    pub node: SessionNode,
}

pub(crate) struct TurnDetail {
    node: Option<SessionNode>,
}

impl TurnDetail {
    pub(crate) fn new() -> Self {
        Self { node: None }
    }

    pub(crate) fn load(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        self.node = Some(node);
        cx.notify();
    }
}

/// 轮耗时人读化（与卡片摘要同口径）。
fn fmt_duration(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        return format!("{secs}秒");
    }
    let mins = secs / 60;
    let rest = secs % 60;
    if mins < 60 {
        return format!("{mins}分{rest}秒");
    }
    format!("{}时{}分", mins / 60, mins % 60)
}

/// 分区标题。
fn section(title: &str, pal: &theme::Palette) -> gpui::Div {
    div()
        .pt_3()
        .pb_1()
        .text_size(theme::fs(theme::FS_SM))
        .text_color(pal.fg_faint)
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
                            .child(node.duration_ms.map(fmt_duration).unwrap_or_default()),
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
                d.child(section(&format!("过程（{} 步）", node.steps.len()), &pal))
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
                    }))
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
