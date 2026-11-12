//! 知识地图的共用小件：状态徽标、当前标记、元信息文字。

use crate::theme::{self, Palette};
use gpui::prelude::*;
use gpui::{div, px};

/// 地图正文的最大宽度：全景/章内都收成一条可读的纵列，不铺满宽屏。
pub(super) const CONTENT_MAX_W: f32 = 760.0;

/// 学习状态徽标（待补 / 学习中 / 已检查 / 已巩固）。
pub(super) fn status_badge(lifecycle: &str, pal: &Palette) -> gpui::Div {
    let color = match lifecycle {
        "学习中" => pal.info,
        "已检查" => pal.ok,
        "已巩固" => pal.accent,
        _ => pal.fg_faint,
    };
    div()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_raised)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(color)
        .child(lifecycle.to_string())
}

/// 「当前」标记：当前学习位置。
pub(super) fn current_badge(pal: &Palette) -> gpui::Div {
    div()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.accent)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.bg)
        .child("当前")
}

/// 次要元信息。
pub(super) fn meta(text: impl Into<String>, pal: &Palette) -> gpui::Div {
    div()
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.fg_dim)
        .child(text.into())
}
