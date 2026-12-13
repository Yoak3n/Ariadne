//! 生成中的卡片（虚线）：状态行 + 你问的那句 + 正文尾部。
//!
//! 占位卡（新卡将来落库的那一格）与原地重试卡（失败卡就地变生成中）共用同一外形；
//! 只在等待期存在，轮末清空、真卡片由会话投影接手。

use std::time::Duration;

use gpui::prelude::*;
use gpui::{div, px, Animation, AnimationExt};
use gpui_kit::component::h_flex;

use super::{CARD_H, CARD_W};
use crate::features::conversation::card_meta::snippet;
use crate::features::conversation::live::LiveTurn;
use crate::theme;

/// 生成中的卡片（虚线）。`pos` 是内容坐标（缩放前）。
pub fn generating_card(
    id: &str,
    pos: gpui::Point<f32>,
    zoom: f32,
    live: &LiveTurn,
    user: Option<&str>,
    branch_no: Option<u32>,
    pal: &crate::theme::Palette,
) -> gpui::Stateful<gpui::Div> {
    let body = live
        .reply_preview()
        .unwrap_or_else(|| live.waiting_text().to_string());
    div()
        .id(gpui::ElementId::Name(id.to_string().into()))
        .absolute()
        .left(px(pos.x * zoom))
        .top(px(pos.y * zoom))
        .w(px(CARD_W * zoom))
        .h(px(CARD_H * zoom))
        .rounded(px(theme::RADIUS_MD * zoom))
        .bg(pal.bg_soft)
        .border_1()
        .border_dashed()
        .border_color(pal.accent)
        .cursor_pointer()
        .p(px(8.0 * zoom))
        .flex()
        .flex_col()
        .gap(px(4.0 * zoom))
        .overflow_hidden()
        .child(status_row(id, live, branch_no, zoom, pal))
        .when_some(user, |d, user| {
            d.child(
                div()
                    .text_size(px(f32::from(theme::fs(theme::FS_SM)) * zoom))
                    .text_color(pal.fg)
                    .truncate()
                    .child(snippet(user, 36)),
            )
        })
        .child(
            div()
                .text_size(px(f32::from(theme::fs(theme::FS_SM)) * zoom))
                .text_color(pal.fg_dim)
                .truncate()
                .child(body),
        )
}

/// 生成中的状态行：支线编号（如果有）+ 会呼吸的点 + 一句「现在在干什么」。
fn status_row(
    id: &str,
    live: &LiveTurn,
    branch_no: Option<u32>,
    zoom: f32,
    pal: &crate::theme::Palette,
) -> gpui::Div {
    let dot = div()
        .w(px(6.0 * zoom))
        .h(px(6.0 * zoom))
        .flex_shrink_0()
        .rounded_full()
        .bg(pal.accent)
        .with_animation(
            format!("{id}-dot"),
            Animation::new(Duration::from_millis(1100))
                .repeat()
                .with_easing(gpui::ease_in_out)
                .with_max_fps(30.0),
            |dot, value| {
                // 0 → 1 → 0 的三角波：两端都淡，循环时不跳。
                let pulse = 1.0 - (value - 0.5).abs() * 2.0;
                dot.opacity(0.3 + 0.7 * pulse)
            },
        );
    h_flex()
        .items_center()
        .gap(px(4.0 * zoom))
        .when_some(branch_no, |row, number| {
            row.child(
                div()
                    .flex_shrink_0()
                    .px(px(4.0 * zoom))
                    .rounded(px(theme::RADIUS_XS * zoom))
                    .bg(pal.bg_hover)
                    .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                    .text_color(pal.info)
                    .child(format!("分支 {number}")),
            )
        })
        .child(dot)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                .text_color(pal.accent)
                .child(live.headline()),
        )
}
