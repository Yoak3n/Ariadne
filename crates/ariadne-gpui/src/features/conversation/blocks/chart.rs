//! 柱状图：按最大值归一化高度，div 绘制，不引入图表依赖。

use ariadne_pipeline::chat::blocks::ChartSpec;
use gpui::prelude::*;
use gpui::{div, px, AnyElement};
use gpui_kit::component::{h_flex, v_flex};

use crate::theme;

/// 柱体最高像素（数值标签与标签行另算）。
pub(crate) const BAR_AREA: f32 = 96.0;
/// 单根柱子的宽度。
const BAR_WIDTH: f32 = 22.0;
/// 标签最多显示几个字符（超出省略）。
const LABEL_CHARS: usize = 6;

/// 数值 → 柱高：按非负最大值归一化；0 / 负数不画柱；正数至少 2px 可见。
pub(crate) fn bar_heights(values: &[f64]) -> Vec<f32> {
    let max = values.iter().copied().fold(0.0_f64, f64::max);
    values
        .iter()
        .map(|value| {
            if *value <= 0.0 || max <= 0.0 {
                return 0.0;
            }
            ((*value / max) as f32 * BAR_AREA).max(2.0)
        })
        .collect()
}

/// 标签按字符截断（保留一个字给省略号）。
pub(crate) fn truncate_label(label: &str, max_chars: usize) -> String {
    let count = label.chars().count();
    if count <= max_chars {
        return label.to_string();
    }
    let take = max_chars.saturating_sub(1).max(1);
    format!("{}…", label.chars().take(take).collect::<String>())
}

/// 数值文字：整数不带小数点（86 而不是 86.0）。
pub(crate) fn format_value(value: f64) -> String {
    value.to_string()
}

/// 一整块柱状图：标题 / 单位 + 柱体 + 数值与标签。
pub(crate) fn render(spec: &ChartSpec, pal: &theme::Palette) -> AnyElement {
    let heights = bar_heights(&spec.values);
    let mut card = v_flex()
        .w_full()
        .gap_2()
        .p_3()
        .rounded(px(theme::RADIUS_MD))
        .border_1()
        .border_color(pal.line)
        .bg(pal.bg_soft);

    let title = spec.title.clone();
    let unit = spec.unit.clone();
    if title.is_some() || unit.is_some() {
        let mut header = h_flex().items_center().gap_2();
        if let Some(title) = title {
            header = header.child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg)
                    .child(title),
            );
        }
        if let Some(unit) = unit {
            header = header.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(format!("单位：{unit}")),
            );
        }
        card = card.child(header);
    }

    card.child(
        h_flex().w_full().items_end().gap_2().children(
            spec.labels
                .iter()
                .zip(&spec.values)
                .zip(heights)
                .map(|((label, value), height)| {
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_dim)
                                .child(format_value(*value)),
                        )
                        .child(
                            v_flex()
                                .h(px(BAR_AREA))
                                .w_full()
                                .justify_end()
                                .items_center()
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(BAR_WIDTH))
                                        .h(px(height))
                                        .rounded(px(theme::RADIUS_XS))
                                        .bg(pal.accent),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_center()
                                .text_ellipsis()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(truncate_label(label, LABEL_CHARS)),
                        )
                }),
        ),
    )
    .into_any_element()
}
