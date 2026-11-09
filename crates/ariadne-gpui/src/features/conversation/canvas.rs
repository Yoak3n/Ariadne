//! 线② 画布渲染：连线、卡片、支线 chip、生成中条。布局坐标与连线表来自 `layout`，
//! 这里只负责把数据画出来——状态与动作住在 `view.rs`。

use std::collections::HashMap;

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode};
use gpui::prelude::*;
use gpui::{div, px};
use gpui_kit::component::v_flex;

use crate::features::conversation::layout::{self, Layout, LinkKind};
use crate::theme;

const CARD_W: f32 = 240.0;
const CARD_H: f32 = 96.0;
const PAD: f32 = 24.0;
/// 连线粗细。
const LINE: f32 = 1.4;

/// 限长摘要：超出的截成「…」结尾，避免画布排版吃长文本。
pub(crate) fn snippet(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max).collect::<String>())
}

/// 轮耗时人读化（毫秒 → 秒 / 分秒 / 时分秒）。
fn fmt_duration(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        return format!("{secs}秒");
    }
    let mins = secs / 60;
    let rest = secs % 60;
    if mins < 60 {
        return format!("{mins}分{rest}秒");
    }
    format!("{}时{}分", mins / 60, mins % 60)
}

/// 轮 id → 节点：布局给坐标，这里给内容。
fn collect_turns<'a>(node: &'a SessionNode, map: &mut HashMap<String, &'a SessionNode>) {
    if node.kind == NodeKind::Turn {
        map.insert(node.id.clone(), node);
    }
    for child in &node.children {
        collect_turns(child, map);
    }
}

/// 卡片绝对坐标 x（列可为负，按最小列补偿）。
fn card_x(p: &layout::Placed, min_col: i32, col_step: f32) -> f32 {
    (p.col - min_col) as f32 * col_step + PAD
}

/// 卡片绝对坐标 y（行从 1 起）。
fn card_y(p: &layout::Placed, row_step: f32) -> f32 {
    p.row as f32 * row_step + PAD
}

/// 一条要画的连线（画布内容坐标；绘制时再加画布原点）。
#[derive(Debug, PartialEq)]
enum DrawnLink {
    /// 链内相邻两轮之间的一条竖线。
    Chain { x: f32, y0: f32, y1: f32 },
    /// 分叉：从分叉轮侧缘平滑弯到支线第一张轮卡顶。
    Fork { sx: f32, sy: f32, tx: f32, ty: f32 },
}

fn drawn_links(layout: &Layout, min_col: i32, col_step: f32, row_step: f32) -> Vec<DrawnLink> {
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
                LinkKind::Fork => {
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
            })
        })
        .collect()
}

/// 画布整体（含包围盒补偿与滚动容器）。`selected` 是点开明细的轮；点卡切换。
pub(crate) fn render(
    tree: &SessionNode,
    layout: &Layout,
    pal: &crate::theme::Palette,
    selected: Option<&str>,
    cx: &mut gpui::Context<super::ConversationView>,
) -> gpui::AnyElement {
    let Some((min_col, max_col, max_row)) = bounds(layout) else {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(pal.fg_dim)
            .text_size(theme::fs(theme::FS_MD))
            .child("还没有轮：主线不开放输入，第一次发送会自动开一条支线")
            .into_any_element();
    };

    let col_step = CARD_W + layout::COL_GAP;
    let row_step = CARD_H + layout::ROW_GAP;
    let content_w = (max_col - min_col) as f32 * col_step + CARD_W + PAD * 2.0;
    let content_h = max_row as f32 * row_step + CARD_H + PAD * 2.0;

    // 连线画布：垫在卡片/ chip 之下（先画的第一层）。
    let link_data = drawn_links(layout, min_col, col_step, row_step);
    let link_color = pal.line;
    let connectors = gpui::canvas(
        move |bounds: gpui::Bounds<gpui::Pixels>, _, _| bounds,
        move |bounds, _, window, _| {
            // paint_path / paint_quad 收的是窗口坐标：内容坐标必须先加画布原点
            // （滚动偏移已经在 bounds.origin 里），否则整张线网会被挪到左上。
            // 画布自己必须显式钉在内容层左上（left/top 0）——只写 size_full 的
            // 绝对定位元素会被摆到自动位置（实测是窗口原点），原点就不是内容层了。
            let origin = bounds.origin;
            let at = |x: f32, y: f32| gpui::point(origin.x + px(x), origin.y + px(y));
            let mut path = gpui::PathBuilder::stroke(px(LINE));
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
                window.paint_path(path, link_color);
            }
        },
    )
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .size_full();

    let mut turns_by_id = HashMap::new();
    collect_turns(tree, &mut turns_by_id);

    let chips = layout.branches.iter().map(|b| {
        let x = (b.col - min_col) as f32 * col_step + PAD;
        let y = b.row as f32 * row_step + PAD;
        // 文案兜底：折叠摘要可能是空串（早期数据），label 也可能为空——
        // 两种都空时给「支线」，绝不画一枚空盒子（实测空盒误导人）。
        let text = match &b.closed {
            Some(s) if !s.trim().is_empty() => snippet(s, 24),
            _ if !b.label.trim().is_empty() => snippet(&b.label, 24),
            _ => "支线".to_string(),
        };
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .max_w(px(CARD_W))
            .rounded(px(theme::RADIUS_SM))
            .bg(pal.bg_raised)
            .border_1()
            .border_color(pal.line)
            .px_2()
            .py_0p5()
            .text_size(theme::fs(theme::FS_XS))
            .text_color(pal.fg_dim)
            .child(text)
    });

    let cards = layout.turns.iter().map(|p| {
        let node = turns_by_id.get(&p.id);
        let is_selected = selected == Some(p.id.as_str());
        let picked: Option<SessionNode> = node.map(|n| (*n).clone());
        div()
            .id(gpui::ElementId::Name(format!("turn-{}", p.id).into()))
            .absolute()
            .left(px(card_x(p, min_col, col_step)))
            .top(px(card_y(p, row_step)))
            .w(px(CARD_W))
            .h(px(CARD_H))
            .rounded(px(theme::RADIUS_MD))
            .bg(pal.bg_soft)
            .when(is_selected, |d| d.border_1().border_color(pal.accent))
            .cursor_pointer()
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .overflow_hidden()
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(node) = &picked {
                    this.on_pick(node.clone(), cx);
                }
            }))
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(match node {
                        Some(n) => format!(
                            "{}{}{}",
                            n.turn
                                .map(|t| format!("#{t}"))
                                .unwrap_or_else(|| "#".into()),
                            n.duration_ms
                                .map(|ms| format!(" · {}", fmt_duration(ms)))
                                .unwrap_or_default(),
                            if n.steps.is_empty() {
                                String::new()
                            } else {
                                format!(" · 过程 {} 步", n.steps.len())
                            }
                        ),
                        None => "#".to_string(),
                    }),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg)
                    .truncate()
                    .child(
                        node.and_then(|n| n.user.clone())
                            .map(|u| snippet(&u, 36))
                            .unwrap_or_else(|| "（无用户输入）".into()),
                    ),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg_dim)
                    .truncate()
                    .child(
                        node.and_then(|n| n.reply.clone())
                            .map(|r| snippet(&r, 72))
                            .unwrap_or_else(|| "（无回复）".into()),
                    ),
            )
    });

    div()
        .id("conversation-canvas")
        .flex_1()
        .min_h_0()
        .overflow_x_scroll()
        .overflow_y_scroll()
        .child(
            div()
                .relative()
                .w(px(content_w))
                .h(px(content_h))
                .child(connectors)
                .children(chips)
                .children(cards),
        )
        .into_any_element()
}

/// 生成中条：等待期把正文与过程实时铺出来（等待期不上黑屏）。
pub(crate) fn render_pending(
    target: Option<&str>,
    reply: &str,
    activity: &[String],
    pal: &crate::theme::Palette,
) -> gpui::AnyElement {
    let last_activity = activity.last().cloned().unwrap_or_default();
    v_flex()
        .mx_3()
        .mb_2()
        .p_2()
        .gap_1()
        .rounded(px(theme::RADIUS_MD))
        .bg(pal.bg_raised)
        .border_1()
        .border_color(pal.accent)
        .child(
            div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.accent)
                .child(format!(
                    "生成中 · {}",
                    target
                        .map(|b| format!("支线 {b}"))
                        .unwrap_or_else(|| "主干".into())
                )),
        )
        .when(!last_activity.is_empty(), |d| {
            d.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .truncate()
                    .child(last_activity),
            )
        })
        .child(
            div()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg)
                .line_height(gpui::relative(theme::LH_BASE))
                .child(if reply.is_empty() {
                    "……".to_string()
                } else {
                    reply.to_string()
                }),
        )
        .into_any_element()
}

/// 包围盒（列可为负；行从 1 起）。没有轮 → None。
fn bounds(layout: &Layout) -> Option<(i32, i32, u32)> {
    let mut min_col = i32::MAX;
    let mut max_col = i32::MIN;
    let mut max_row = 0u32;
    for p in &layout.turns {
        min_col = min_col.min(p.col);
        max_col = max_col.max(p.col);
        max_row = max_row.max(p.row);
    }
    (min_col != i32::MAX).then_some((min_col, max_col, max_row))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::conversation::layout::{Link, Placed};

    /// 链线在卡片中缝、分叉线从侧缘中间出发、落到目标卡顶。
    #[test]
    fn links_anchor_to_card_edges() {
        let layout = Layout {
            turns: vec![
                Placed {
                    id: "t1".into(),
                    col: 0,
                    row: 1,
                },
                Placed {
                    id: "t2".into(),
                    col: 0,
                    row: 2,
                },
                Placed {
                    id: "t3".into(),
                    col: 1,
                    row: 2,
                },
            ],
            branches: Vec::new(),
            links: vec![
                Link {
                    from: "t1".into(),
                    to: "t2".into(),
                    kind: LinkKind::Chain,
                },
                Link {
                    from: "t1".into(),
                    to: "t3".into(),
                    kind: LinkKind::Fork,
                },
            ],
        };
        let col_step = CARD_W + layout::COL_GAP;
        let row_step = CARD_H + layout::ROW_GAP;
        let drawn = drawn_links(&layout, 0, col_step, row_step);
        assert_eq!(
            drawn,
            vec![
                DrawnLink::Chain {
                    x: PAD + CARD_W / 2.0,
                    y0: PAD + row_step + CARD_H,
                    y1: PAD + row_step * 2.0,
                },
                DrawnLink::Fork {
                    sx: PAD + CARD_W,
                    sy: PAD + row_step + CARD_H / 2.0,
                    tx: PAD + col_step + CARD_W / 2.0,
                    ty: PAD + row_step * 2.0,
                },
            ]
        );
    }
}
