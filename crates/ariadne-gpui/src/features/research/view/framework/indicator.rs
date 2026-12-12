//! 落点预览：前/后画插入线，子节点画虚线槽位，告诉用户松手后会落在哪。

use std::collections::HashMap;

use gpui::prelude::*;
use gpui::{div, px, AnyElement, Pixels, Point};

use crate::features::research::draft::{DropZone, CARD_H, CARD_W, GAP_Y};
use crate::theme;
use crate::theme::Palette;

use super::super::DropTarget;

/// 松手后新连上的那条线（内容坐标：起点 → 终点）。
///
/// 子节点从目标卡右缘连到虚线槽位；前/后从新父节点右缘连到插入线所在的空隙。
pub(super) fn preview_link(
    drop: &DropTarget,
    positions: &HashMap<String, (f32, f32)>,
) -> Option<(f32, f32, f32, f32)> {
    let (tx, ty) = *positions.get(&drop.target)?;
    let (px0, py0) = *positions.get(&drop.parent)?;
    let start = (px0 + CARD_W, py0 + CARD_H / 2.0);
    let end = match drop.zone {
        DropZone::Child => (tx + drop.offset.0, ty + drop.offset.1 + CARD_H / 2.0),
        DropZone::Before => (tx, ty - GAP_Y / 2.0),
        DropZone::After => (tx, ty + CARD_H + GAP_Y / 2.0),
    };
    Some((start.0, start.1, end.0, end.1))
}

/// 按当前落点画一个提示层；目标卡不在布局里时返回 `None`。
pub(super) fn drop_indicator(
    drop: &DropTarget,
    positions: &HashMap<String, (f32, f32)>,
    pan: Point<Pixels>,
    zoom: f32,
    pal: Palette,
) -> Option<AnyElement> {
    let (tx, ty) = *positions.get(&drop.target)?;
    Some(match drop.zone {
        DropZone::Before | DropZone::After => {
            let line_h = (3.0 * zoom).max(2.0);
            // 两端各伸出一点：拖拽卡片盖在光标上时，插入线仍能从两侧看到。
            let overhang = 12.0;
            let line_y = if drop.zone == DropZone::Before {
                ty - GAP_Y / 2.0
            } else {
                ty + CARD_H + GAP_Y / 2.0
            };
            div()
                .absolute()
                .left(pan.x + px((tx - overhang) * zoom))
                .top(pan.y + px(line_y * zoom) - px(line_h / 2.0))
                .w(px((CARD_W + overhang * 2.0) * zoom))
                .h(px(line_h))
                .rounded(px(theme::RADIUS_XS))
                .bg(pal.info)
                .into_any_element()
        }
        DropZone::Child => div()
            .absolute()
            .left(pan.x + px((tx + drop.offset.0) * zoom))
            .top(pan.y + px((ty + drop.offset.1) * zoom))
            .w(px(CARD_W * zoom))
            .h(px(CARD_H * zoom))
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_dashed()
            .border_color(pal.info)
            .bg(pal.info.opacity(0.12))
            .into_any_element(),
    })
}
