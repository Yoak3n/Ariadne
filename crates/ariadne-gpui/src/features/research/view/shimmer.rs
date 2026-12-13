//! 运行中的浮光文字：状态文本上扫一道光，替代转圈图标。
//!
//! 统一收在这里，避免每个状态行各写一份时长/宽度。

use std::time::Duration;

use gpui::prelude::*;
use gpui::{Hsla, Pixels, SharedString};
use gpui_kit::component::shimmer::ShimmerText;

/// 一段会扫光的运行状态文字。
pub fn shimmer(
    id: impl Into<gpui::ElementId>,
    text: impl Into<SharedString>,
    size: Pixels,
    color: Hsla,
) -> ShimmerText {
    ShimmerText::new(text)
        .id(id)
        .text_size(size)
        .text_color(color)
        .duration(Duration::from_millis(1600))
        .spread(0.35)
}
