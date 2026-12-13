//! 画布连线：链内竖线、分叉曲线，以及生成中占位卡接过来的那一条。
//!
//! 内容是纯数据（`DrawnLink`）＋一层绘制元素；坐标是**内容坐标**（绘制时再加画布原点）。

use std::collections::HashMap;

use gpui::prelude::*;
use gpui::px;

use super::{card_x, card_y, CARD_H, CARD_W, PAD};
use crate::features::conversation::layout::{self, Layout, LinkKind};
use crate::features::conversation::pending_spot::PendingSpot;

/// 一条要画的连线（画布内容坐标；绘制时再加画布原点）。
#[derive(Debug, PartialEq)]
pub enum DrawnLink {
    /// 链内相邻两轮之间的一条竖线。
    Chain { x: f32, y0: f32, y1: f32 },
    /// 分叉：从分叉轮侧缘平滑弯到支线第一张轮卡顶。
    Fork { sx: f32, sy: f32, tx: f32, ty: f32 },
}

/// 分叉线：从来源卡侧缘中间平滑弯到目标卡顶中缝。
/// `(fx, fy)` / `(tx, ty)` 都是卡片左上角（内容坐标）。
pub fn fork_from(fx: f32, fy: f32, tx: f32, ty: f32) -> DrawnLink {
    let (sx, sy) = if tx > fx {
        (fx + CARD_W, fy + CARD_H / 2.0)
    } else {
        (fx, fy + CARD_H / 2.0)
    };
    DrawnLink::Fork {
        sx,
        sy,
        tx: tx + CARD_W / 2.0,
        ty,
    }
}

/// 树里已有的连线（链 + 叉）→ 内容坐标。
pub fn drawn_links(layout: &Layout, min_col: i32, col_step: f32, row_step: f32) -> Vec<DrawnLink> {
    let pos: HashMap<&str, (f32, f32)> = layout
        .turns
        .iter()
        .map(|p| {
            (
                p.id.as_str(),
                (card_x(p, min_col, col_step), card_y(p, row_step)),
            )
        })
        .collect();
    layout
        .links
        .iter()
        .filter_map(|link| {
            let (fx, fy) = *pos.get(link.from.as_str())?;
            let (tx, ty) = *pos.get(link.to.as_str())?;
            Some(match link.kind {
                LinkKind::Chain => DrawnLink::Chain {
                    x: fx + CARD_W / 2.0,
                    y0: fy + CARD_H,
                    y1: ty,
                },
                LinkKind::Fork => fork_from(fx, fy, tx, ty),
            })
        })
        .collect()
}

/// 折叠摘要卡的两条线：分叉轮 → 摘要卡；展开时摘要卡 → 第一张轮卡。
pub fn summary_links(
    layout: &Layout,
    min_col: i32,
    col_step: f32,
    row_step: f32,
) -> Vec<DrawnLink> {
    let mut out = Vec::new();
    for summary in &layout.summaries {
        let sx = (summary.col - min_col) as f32 * col_step + PAD;
        let sy = summary.row as f32 * row_step + PAD;
        if let Some(anchor) = &summary.anchor {
            if let Some(from) = layout.turns.iter().find(|placed| &placed.id == anchor) {
                out.push(fork_from(
                    card_x(from, min_col, col_step),
                    card_y(from, row_step),
                    sx,
                    sy,
                ));
            }
        }
        if summary.expanded {
            if let Some(first) = layout
                .turns
                .iter()
                .find(|placed| placed.col == summary.col && placed.row == summary.row + 1)
            {
                out.push(DrawnLink::Chain {
                    x: sx + CARD_W / 2.0,
                    y0: sy + CARD_H,
                    y1: card_y(first, row_step),
                });
            }
        }
    }
    out
}

/// 占位卡与锚点之间的连线（内容坐标）：链是竖线，叉是平滑曲线。
pub fn ghost_link(
    from: &layout::Placed,
    spot: &PendingSpot,
    kind: &LinkKind,
    min_col: i32,
    col_step: f32,
    row_step: f32,
) -> DrawnLink {
    let fx = card_x(from, min_col, col_step);
    let fy = card_y(from, row_step);
    let tx = (spot.col - min_col) as f32 * col_step + PAD;
    let ty = spot.row as f32 * row_step + PAD;
    match kind {
        LinkKind::Chain => DrawnLink::Chain {
            x: tx + CARD_W / 2.0,
            y0: fy + CARD_H,
            y1: ty,
        },
        LinkKind::Fork => fork_from(fx, fy, tx, ty),
    }
}

/// 连线层元素：垫在卡片 / chip 之下（先画的第一层）。
pub fn connectors(
    link_data: Vec<DrawnLink>,
    zoom: f32,
    color: gpui::Hsla,
    stroke: f32,
) -> gpui::AnyElement {
    gpui::canvas(
        move |bounds: gpui::Bounds<gpui::Pixels>, _, _| bounds,
        move |bounds, _, window, _| {
            // paint_path / paint_quad 收的是窗口坐标：内容坐标必须先加画布原点
            // （滚动偏移已经在 bounds.origin 里），否则整张线网会被挪到左上。
            // 画布自己必须显式钉在内容层左上（left/top 0）——只写 size_full 的
            // 绝对定位元素会被摆到自动位置（实测是窗口原点），原点就不是内容层了。
            let origin = bounds.origin;
            let at = |x: f32, y: f32| gpui::point(origin.x + px(x * zoom), origin.y + px(y * zoom));
            let mut path = gpui::PathBuilder::stroke(px(stroke));
            for link in &link_data {
                match link {
                    DrawnLink::Chain { x, y0, y1 } => {
                        path.move_to(at(*x, *y0));
                        path.line_to(at(*x, *y1));
                    }
                    DrawnLink::Fork { sx, sy, tx, ty } => {
                        // 出侧缘时切线是横的、进卡片顶时切线是竖的——两端都顺，
                        // 不留 90° 硬拐角（三段直线肘形实测太生硬）。
                        let dx = tx - sx;
                        let dy = ty - sy;
                        path.move_to(at(*sx, *sy));
                        path.cubic_bezier_to(
                            at(*tx, *ty),
                            at(*sx + dx * 0.55, *sy),
                            at(*tx, *sy + dy * 0.45),
                        );
                    }
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .size_full()
    .into_any_element()
}
