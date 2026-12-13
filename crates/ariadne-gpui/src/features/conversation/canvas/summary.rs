//! 折叠支线的摘要卡：和轮卡同宽同高、同一列，点它展开/收起下面的轮卡。
//!
//! 和普通轮卡要有**一眼可见的区别**：背后摞着两层纸（收起来的轮卡）、info 色描边与
//! 左侧色条、底部一条整宽的「展开 N 轮 / 收起」按钮——不是只靠一个很小的三角。
//! 正文是收敛摘要；分支编号只在这里出现一次，展开后的轮卡再各自带编号。

use gpui::prelude::*;
use gpui::{div, px};
use gpui_kit::component::h_flex;

use super::{CARD_H, CARD_W};
use crate::features::conversation::card_meta::{branch_number, snippet};
use crate::features::conversation::layout::SummaryCard;
use crate::features::conversation::ConversationView;
use crate::theme;

/// 一张折叠摘要卡。`x` / `y` 是内容坐标（缩放前）。
pub fn summary_card(
    summary: &SummaryCard,
    x: f32,
    y: f32,
    zoom: f32,
    pal: &crate::theme::Palette,
    cx: &mut gpui::Context<ConversationView>,
) -> gpui::Div {
    let branch = summary.branch.clone();
    let number = branch_number(&summary.branch);
    let text = if summary.text.trim().is_empty() {
        "（已折叠）".to_string()
    } else {
        snippet(summary.text.trim(), 80)
    };
    let (chevron, action) = if summary.expanded {
        ("▴", "收起".to_string())
    } else if summary.turns > 0 {
        ("▾", format!("展开 {} 轮", summary.turns))
    } else {
        ("▾", "展开".to_string())
    };

    div()
        .absolute()
        .left(px(x * zoom))
        .top(px(y * zoom))
        .w(px(CARD_W * zoom))
        .h(px(CARD_H * zoom))
        .relative()
        // 纸堆：两层错位的底卡，暗示「下面还压着几轮」。
        .child(backing(6.0, zoom, pal))
        .child(backing(3.0, zoom, pal))
        .child(
            div()
                .id(gpui::ElementId::Name(
                    format!("fold-{}", summary.branch).into(),
                ))
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(CARD_W * zoom))
                .h(px(CARD_H * zoom))
                .rounded(px(theme::RADIUS_MD * zoom))
                .bg(pal.bg_soft)
                .border_1()
                .border_color(pal.info.opacity(0.45))
                .border_l(px(4.0 * zoom))
                .p(px(8.0 * zoom))
                .flex()
                .flex_col()
                .gap(px(4.0 * zoom))
                .overflow_hidden()
                .cursor_pointer()
                .hover(|d| d.border_color(pal.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // 点摘要卡不算点轮卡：不要同时把右栏切走。
                    cx.stop_propagation();
                    this.toggle_fold(branch.clone(), cx);
                }))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(4.0 * zoom))
                        .min_w_0()
                        .when_some(number, |row, number| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(4.0 * zoom))
                                    .rounded(px(theme::RADIUS_XS * zoom))
                                    .bg(pal.info.opacity(0.14))
                                    .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                                    .text_color(pal.info)
                                    .child(format!("分支 {number}")),
                            )
                        })
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                                .text_color(pal.fg_faint)
                                .child("已折叠"),
                        ),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(f32::from(theme::fs(theme::FS_SM)) * zoom))
                        .text_color(pal.fg_dim)
                        .child(text),
                )
                .child(div().flex_1())
                // 明确的开关：整宽按钮 + 大字箭头；收起时是「展开 N 轮」。
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_center()
                        .gap(px(4.0 * zoom))
                        .py(px(2.0 * zoom))
                        .rounded(px(theme::RADIUS_SM * zoom))
                        .bg(pal.info.opacity(0.14))
                        .text_size(px(f32::from(theme::fs(theme::FS_MD)) * zoom))
                        .text_color(pal.info)
                        .child(chevron)
                        .child(action),
                ),
        )
}

/// 摘要卡背后错位的一层纸。
fn backing(offset: f32, zoom: f32, pal: &crate::theme::Palette) -> gpui::Div {
    div()
        .absolute()
        .left(px(offset * zoom))
        .top(px(offset * zoom))
        .w(px(CARD_W * zoom))
        .h(px(CARD_H * zoom))
        .rounded(px(theme::RADIUS_MD * zoom))
        .bg(pal.bg)
        .border_1()
        .border_color(pal.info.opacity(0.18))
}
