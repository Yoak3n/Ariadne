//! callout 容器：四种 tone 的色条、小标题与 Markdown 正文。

use ariadne_pipeline::chat::blocks::CalloutTone;
use gpui::prelude::*;
use gpui::{div, px, AnyElement, Hsla};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex};

use crate::theme;

/// tone → 色条 / 标签的语义色：insight→info，pitfall→warning，analogy→accent，
/// note→line（备注不抢眼）。
pub(crate) fn tone_color(tone: CalloutTone, pal: &theme::Palette) -> Hsla {
    match tone {
        CalloutTone::Insight => pal.info,
        CalloutTone::Pitfall => pal.warning,
        CalloutTone::Analogy => pal.accent,
        CalloutTone::Note => pal.line,
    }
}

/// 备注的标签用正文灰（line 太淡），其余用 tone 色。
fn label_color(tone: CalloutTone, pal: &theme::Palette) -> Hsla {
    match tone {
        CalloutTone::Note => pal.fg_dim,
        _ => tone_color(tone, pal),
    }
}

/// 一个 callout：左侧 3px 色条 + 圆角浅底 + 小标题 + Markdown 正文。
pub(crate) fn render(
    id: String,
    tone: CalloutTone,
    text: &str,
    pal: &theme::Palette,
) -> AnyElement {
    h_flex()
        .w_full()
        .items_stretch()
        .rounded(px(theme::RADIUS_MD))
        .border_1()
        .border_color(pal.line)
        .bg(pal.bg_soft)
        .overflow_hidden()
        .child(div().w(px(3.0)).flex_shrink_0().bg(tone_color(tone, pal)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .p_3()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(label_color(tone, pal))
                        .child(tone.label()),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_LOOSE))
                        .child(TextView::markdown(id, text.to_string())),
                ),
        )
        .into_any_element()
}
