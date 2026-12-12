//! 拖拽预览视图：整棵子树按画布缩放画出来，起拖后后代从原位收归到鼠标处、化为虚影。
//!
//! 位置由官方 `on_drag` 协议保证：预览左上角 = 被拖卡片左上角，所以 t=0 与画布上的
//! 原卡片完全重合；动画只在预览内部做「收归」，不碰真实树。

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    div, ease_out_quint, point, px, Animation, AnimationExt as _, Context, Div, ElementId, Pixels,
    Point, Render, Window,
};
use gpui_kit::component::ActiveTheme as _;

use crate::features::research::draft::{PreviewGhost, SubtreePreview, CARD_H, CARD_W};
use crate::theme;
use crate::theme::Palette;

/// 收归动画时长（毫秒）。
const COLLAPSE_MS: u64 = 210;
/// 收归后的虚影不透明度。
const GHOST_OPACITY: f32 = 0.3;

static ANIMATION_SEQ: AtomicU64 = AtomicU64::new(0);

/// 每次起拖一个新的预览 id：元素状态不跨拖拽复用动画起点。
pub(super) fn next_animation_id() -> u64 {
    ANIMATION_SEQ.fetch_add(1, Ordering::Relaxed)
}

/// 官方协议要求的拖拽预览。
pub(super) struct DragGhostView {
    /// 被拖子树快照；缺省时什么都不画。
    pub preview: Option<SubtreePreview>,
    /// 起拖时的画布缩放。
    pub zoom: f32,
    /// 抓取点（相对卡片左上角），收归落点以它为中心。
    pub cursor: Point<Pixels>,
    /// 本次拖拽的动画 id。
    pub animation: u64,
}

impl Render for DragGhostView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(preview) = self.preview.clone() else {
            return div().into_any_element();
        };
        let pal = theme::palette(cx.theme().is_dark());
        let zoom = self.zoom;
        let cursor = self.cursor;
        div()
            .with_animation(
                ElementId::Name(format!("framework-drag-{}", self.animation).into()),
                Animation::new(Duration::from_millis(COLLAPSE_MS)).with_easing(ease_out_quint()),
                move |_, delta| preview_root(&preview, zoom, cursor, delta, pal),
            )
            .into_any_element()
    }
}

fn preview_root(
    preview: &SubtreePreview,
    zoom: f32,
    cursor: Point<Pixels>,
    delta: f32,
    pal: Palette,
) -> Div {
    let font = (theme::FS_SM * zoom).max(10.0);
    let links = preview
        .links
        .iter()
        .map(|(parent, child)| {
            let from = match parent {
                None => (0.0, 0.0),
                Some(index) => ghost_position(&preview.ghosts[*index], *index, cursor, zoom, delta),
            };
            let to = ghost_position(&preview.ghosts[*child], *child, cursor, zoom, delta);
            (from, to)
        })
        .collect::<Vec<_>>();
    let connectors = gpui::canvas(
        |bounds, _, _| bounds,
        move |bounds, _, window, _| {
            let origin = bounds.origin;
            let at = |x: f32, y: f32| point(origin.x + px(x * zoom), origin.y + px(y * zoom));
            let mut path = gpui::PathBuilder::stroke(px((1.4 * zoom).max(0.8)));
            for &((sx, sy), (tx, ty)) in &links {
                let sx = sx + CARD_W;
                let sy = sy + CARD_H / 2.0;
                let ty = ty + CARD_H / 2.0;
                let dx = tx - sx;
                path.move_to(at(sx, sy));
                path.cubic_bezier_to(at(tx, ty), at(sx + dx * 0.5, sy), at(tx - dx * 0.5, ty));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, pal.line.opacity((1.0 - delta).clamp(0.0, 1.0) * 0.8));
            }
        },
    )
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .size_full();

    let mut root = div()
        .relative()
        .w(px((preview.width * zoom).max(1.0)))
        .h(px((preview.height * zoom).max(1.0)))
        .child(connectors);

    for (index, ghost) in preview.ghosts.iter().enumerate() {
        let (x, y) = ghost_position(ghost, index, cursor, zoom, delta);
        root = root.child(
            div()
                .absolute()
                .left(px(x * zoom))
                .top(px(y * zoom))
                .w(px(CARD_W * zoom))
                .min_h(px(CARD_H * zoom))
                .px_2()
                .py_1()
                .rounded(px(theme::RADIUS_MD))
                .bg(pal.bg_soft)
                .border_1()
                .border_color(pal.line)
                .opacity(ghost_opacity(delta))
                .text_size(px(font))
                .text_color(pal.fg)
                .child(ghost.label.clone()),
        );
    }

    root.child(
        div()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .w(px(CARD_W * zoom))
            .min_h(px(CARD_H * zoom))
            .px_2()
            .py_1()
            .rounded(px(theme::RADIUS_MD))
            .bg(pal.bg_raised)
            .border_1()
            .border_color(pal.accent)
            .shadow_lg()
            .text_size(px(font))
            .text_color(pal.fg)
            .child(preview.label.clone()),
    )
}

/// 第 `index` 个后代在 `delta` 时刻的位置（内容坐标，相对被拖卡片）。
fn ghost_position(
    ghost: &PreviewGhost,
    index: usize,
    cursor: Point<Pixels>,
    zoom: f32,
    delta: f32,
) -> (f32, f32) {
    let (target_x, target_y) = ghost_target(index, cursor, zoom);
    (
        lerp(ghost.dx, target_x, delta),
        lerp(ghost.dy, target_y, delta),
    )
}

/// 收归落点：以光标为中心，稍微错开一点叠放，虚影才能从卡片边缘露出来。
fn ghost_target(index: usize, cursor: Point<Pixels>, zoom: f32) -> (f32, f32) {
    let center_x = f32::from(cursor.x) / zoom - CARD_W / 2.0;
    let center_y = f32::from(cursor.y) / zoom - CARD_H / 2.0;
    let dx = ((index % 3) as f32 - 1.0) * 6.0;
    let dy = (((index / 3) as f32) * 4.0).min(16.0);
    (center_x + dx, center_y + dy)
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

fn ghost_opacity(delta: f32) -> f32 {
    1.0 - (1.0 - GHOST_OPACITY) * delta.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ghost() -> PreviewGhost {
        PreviewGhost {
            id: "a".into(),
            label: "章一".into(),
            dx: 264.0,
            dy: 36.0,
        }
    }

    #[test]
    fn ghost_starts_at_its_layout_position() {
        let ghost = ghost();
        let cursor = point(px(100.0), px(26.0));
        assert_eq!(
            ghost_position(&ghost, 0, cursor, 2.0, 0.0),
            (ghost.dx, ghost.dy)
        );
    }

    #[test]
    fn ghost_collapses_on_the_cursor() {
        let ghost = ghost();
        let cursor = point(px(100.0), px(26.0));
        let (x, y) = ghost_position(&ghost, 1, cursor, 2.0, 1.0);
        assert!((x + CARD_W / 2.0 - 50.0).abs() <= 6.0, "水平以光标为中心");
        assert!((y + CARD_H / 2.0 - 13.0).abs() <= 4.0, "垂直以光标为中心");
        assert!(ghost_opacity(1.0) < 0.5);
    }
}
