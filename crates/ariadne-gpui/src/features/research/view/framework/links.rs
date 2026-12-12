//! 画布连线：父右缘 → 子左缘的三次曲线。
//!
//! 拖拽时额外画一条「松手后会新增」的线：info 色、更粗、不透明度更高，
//! 和现有连线一眼区分开。

use gpui::prelude::*;
use gpui::{point, px, AnyElement, Pixels, Point};

use crate::theme::Palette;

/// 画一层连线（内容坐标 × 缩放 + 平移）。
///
/// `preview` 是新连上的那条（内容坐标端点）；`None` 时只画现有连线。
pub(super) fn connectors(
    link_data: Vec<(f32, f32, f32, f32)>,
    preview: Option<(f32, f32, f32, f32)>,
    zoom: f32,
    pan: Point<Pixels>,
    pal: Palette,
) -> AnyElement {
    gpui::canvas(
        |bounds: gpui::Bounds<gpui::Pixels>, _, _| bounds,
        move |bounds, _, window, _| {
            let origin = bounds.origin;
            let at = |x: f32, y: f32| {
                point(
                    origin.x + px(x * zoom) + pan.x,
                    origin.y + px(y * zoom) + pan.y,
                )
            };
            let mut path = gpui::PathBuilder::stroke(px((1.4 * zoom).max(0.8)));
            for (sx, sy, tx, ty) in &link_data {
                let dx = tx - sx;
                path.move_to(at(*sx, *sy));
                path.cubic_bezier_to(
                    at(*tx, *ty),
                    at(*sx + dx * 0.5, *sy),
                    at(*tx - dx * 0.5, *ty),
                );
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, pal.line);
            }

            if let Some((sx, sy, tx, ty)) = preview {
                let dx = tx - sx;
                let mut path = gpui::PathBuilder::stroke(px((2.0 * zoom).max(1.5)));
                path.move_to(at(sx, sy));
                path.cubic_bezier_to(at(tx, ty), at(sx + dx * 0.5, sy), at(tx - dx * 0.5, ty));
                if let Ok(path) = path.build() {
                    window.paint_path(path, pal.info.opacity(0.85));
                }
            }
        },
    )
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .size_full()
    .into_any_element()
}
