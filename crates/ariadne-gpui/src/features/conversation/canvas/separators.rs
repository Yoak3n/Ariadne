//! 章分隔线：主干相邻两轮换了章，就在两卡之间的空隙画一条虚线（左右两段 + 章名）。
//!
//! 只认主干（第 0 列）——支线是提问，不分章。台账里没有章归属的轮（旧会话 / 尚未落账的
//! 在途轮）不画线，也不打断前一段的比较。

use std::collections::HashMap;

use ariadne_pipeline::chat::tree::SessionNode;
use gpui::prelude::*;
use gpui::{div, px};

use super::PAD;
use crate::course_map::ChapterMark;
use crate::features::conversation::layout::{self, Layout};
use crate::theme;

/// 画布这一帧的章分隔线（内容坐标已乘 zoom）。
pub(super) fn render(
    layout: &Layout,
    turns_by_id: &HashMap<String, &SessionNode>,
    chapters: &HashMap<u32, ChapterMark>,
    row_step: f32,
    content_w: f32,
    zoom: f32,
    pal: &theme::Palette,
) -> Vec<gpui::AnyElement> {
    let mut trunk: Vec<&layout::Placed> = layout
        .turns
        .iter()
        .filter(|placed| placed.col == 0)
        .collect();
    trunk.sort_by_key(|placed| placed.row);

    let mut out = Vec::new();
    let mut prev_chapter: Option<&ChapterMark> = None;
    for placed in trunk {
        let chapter = turns_by_id
            .get(&placed.id)
            .and_then(|node| node.turn)
            .and_then(|turn| chapters.get(&turn));
        if let (Some(prev), Some(chapter)) = (prev_chapter, chapter) {
            if prev.id != chapter.id {
                let y = (placed.row as f32 * row_step + PAD - layout::ROW_GAP / 2.0) * zoom;
                out.push(
                    div()
                        .absolute()
                        .left(px(PAD * zoom))
                        .top(px(y))
                        .w(px(content_w - PAD * 2.0 * zoom))
                        .flex()
                        .items_center()
                        .gap(px(8.0 * zoom))
                        .child(dashed_line(pal))
                        .child(
                            div()
                                .flex_shrink_0()
                                .max_w(px(220.0 * zoom))
                                .truncate()
                                .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                                .text_color(pal.fg_dim)
                                .child(chapter.label.clone()),
                        )
                        .child(dashed_line(pal))
                        .into_any_element(),
                );
            }
        }
        prev_chapter = chapter;
    }
    out
}

fn dashed_line(pal: &theme::Palette) -> impl IntoElement {
    div()
        .flex_1()
        .border_t_1()
        .border_dashed()
        .border_color(pal.line)
}
