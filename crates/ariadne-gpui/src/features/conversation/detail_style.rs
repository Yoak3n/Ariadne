//! 右栏/实时面共用的版面小件：分区标题与结构角标。

use gpui::prelude::*;
use gpui::{div, px};
use gpui_kit::component::h_flex;

use crate::theme;

/// 分区标题（用户 / 回复）：细边框角标 + 右侧细线——这是版面结构，不是授课正文。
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
