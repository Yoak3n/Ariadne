//! 过程明细：思考 + 工具往返的折叠块（从 `detail.rs` 拆出）。

use ariadne_pipeline::chat::tree::SessionNode;
use gpui::prelude::*;
use gpui::{div, px, AnyElement, ClickEvent, Context};
use gpui_kit::component::{h_flex, v_flex};

use super::detail::TurnDetail;
use crate::theme;

/// 折叠头 +（展开时）思考/工具明细。
pub(super) fn render(
    node: &SessionNode,
    open: bool,
    pal: &theme::Palette,
    cx: &mut Context<TurnDetail>,
) -> AnyElement {
    let tools: usize = node.steps.iter().map(|step| step.calls.len()).sum();
    let summary = if tools > 0 {
        format!("{} 步 · {} 次工具", node.steps.len(), tools)
    } else {
        format!("{} 步", node.steps.len())
    };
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
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_process(cx)))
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
                                            .text_color(if call.note.is_some() {
                                                pal.fg
                                            } else {
                                                pal.info
                                            })
                                            .child(match &call.note {
                                                Some(note) => note.clone(),
                                                None => format!("工具 {}", call.name),
                                            }),
                                    )
                                    .when(call.note.is_some(), |d| {
                                        d.child(
                                            div()
                                                .text_size(theme::fs(theme::FS_XS))
                                                .text_color(pal.fg_faint)
                                                .child(format!("工具 {}", call.name)),
                                        )
                                    })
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
        .into_any_element()
}

/// 工具参数/结果限长（详情面比卡片宽松，但仍限）。
fn store_snip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max).collect::<String>())
}
