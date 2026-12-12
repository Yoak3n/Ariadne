//! 实时面的只读 quiz：题干 + 选项，不判分、不显示答案。

use ariadne_pipeline::chat::blocks::QuizSpec;
use gpui::prelude::*;
use gpui::{div, px, AnyElement};
use gpui_kit::component::h_flex;

use super::quiz_shared::{container, mode_badge};
use crate::theme;

pub(crate) fn render_static(id: &str, spec: &QuizSpec, pal: &theme::Palette) -> AnyElement {
    let mut card = container(pal).child(
        h_flex()
            .items_start()
            .gap_2()
            .child(mode_badge(spec.mode, pal))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::fs(theme::FS_BASE))
                    .text_color(pal.fg)
                    .child(spec.question.clone()),
            ),
    );
    for (index, option) in spec.options.iter().enumerate() {
        card = card.child(
            h_flex()
                .id(format!("{id}-option-{}", index + 1))
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(px(theme::RADIUS_SM))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.fg_faint)
                        .child("○"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg_dim)
                        .child(format!("{}. {option}", index + 1)),
                ),
        );
    }
    card.child(
        div()
            .pt_1()
            .text_size(theme::fs(theme::FS_XS))
            .text_color(pal.fg_faint)
            .child("本节结束后可作答"),
    )
    .into_any_element()
}
