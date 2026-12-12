//! quiz 两种视图共用的小件：容器与单选 / 多选角标。

use ariadne_pipeline::chat::blocks::QuizMode;
use gpui::prelude::*;
use gpui::{div, px};
use gpui_kit::component::v_flex;

use crate::theme;

/// quiz 卡片外框（实时面与详情面一致）。
pub(crate) fn container(pal: &theme::Palette) -> gpui::Div {
    v_flex()
        .w_full()
        .gap_2()
        .p_3()
        .rounded(px(theme::RADIUS_MD))
        .border_1()
        .border_color(pal.line)
        .bg(pal.bg_soft)
}

/// 单选 / 多选角标。
pub(crate) fn mode_badge(mode: QuizMode, pal: &theme::Palette) -> gpui::Div {
    let label = match mode {
        QuizMode::Single => "单选",
        QuizMode::Multi => "多选",
    };
    div()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_hover)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.info)
        .child(label)
}
