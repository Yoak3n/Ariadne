//! 线② 画布渲染：连线、卡片、折叠摘要卡。布局坐标与连线表来自 `layout`，
//! 这里只负责把数据画出来——状态与动作住在 `view/`；连线、摘要卡与生成中卡片各自成文件。

use std::collections::HashMap;

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};
use gpui::prelude::*;
use gpui::{div, px};
use gpui_kit::component::h_flex;

use crate::course_map::ChapterMark;
use crate::features::conversation::card_meta::{self, snippet};
use crate::features::conversation::layout::{self, Layout};
use crate::features::conversation::live::LiveTurn;
use crate::features::conversation::pending_spot::{self, PendingSpot};
use crate::theme;

mod generating;
mod links;
mod separators;
mod summary;

use generating::generating_card;
use summary::summary_card;

const CARD_W: f32 = 240.0;
const CARD_H: f32 = 96.0;
const PAD: f32 = 24.0;
/// 连线粗细。
const LINE: f32 = 1.4;
/// 生成中占位卡的节点 id（不是树里的轮，点了回到实时输出）。
const GHOST_ID: &str = "__ghost__";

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

/// 画布的平移/缩放视口。`handle` 只用来取画布在窗口里的位置（缩放锚点换算）。
pub struct Viewport<'a> {
    pub pan: gpui::Point<gpui::Pixels>,
    pub zoom: f32,
    pub handle: &'a gpui::ScrollHandle,
}

/// 画布这一帧的交互状态（选中 / 悬停 / 忙 + 可做的卡片动作 + 视口）。
pub struct CanvasState<'a> {
    /// 点开着明细的轮。
    pub selected: Option<&'a str>,
    /// 鼠标正停在的轮卡（悬停才露出「分支」）。
    pub hovered: Option<&'a str>,
    /// 有轮在跑（卡片动作整体收起）。
    pub busy: bool,
    /// 能给「重试本节」的那张卡（最近的主干轮且失败；其余卡不给）。
    pub retryable: Option<&'a str>,
    /// 主干轮是否都不拦「分支」：失败轮之后开分支会让失败轮无法原地续跑。
    pub branchable: bool,
    /// 生成中的占位卡（实时状态 + 落在哪条支线 + 是否原地重试）。
    pub pending: Option<PendingCard<'a>>,
    /// 轮号 → 所属章（主干换章时画分隔虚线）。
    pub chapters: &'a HashMap<u32, ChapterMark>,
    pub viewport: Viewport<'a>,
    pub grabbing: bool,
}

/// 生成中的占位卡：新卡片将来落库的那一格。
pub struct PendingCard<'a> {
    /// 这一轮落在哪条支线（`None` = 主干）。
    pub branch: Option<&'a str>,
    /// 实时状态（状态行 / 你问的那句 / 正文尾部）。
    pub live: &'a LiveTurn,
    /// 正在**原地重试**的那张卡：占位卡不出现，那一格就地显示成生成中。
    pub retrying: Option<&'a str>,
}

/// 卡片内容包围盒（内容坐标）：`(min_x, min_y, width, height)`。
///
/// 只算轮卡（chip 与卡片同网格，不会越界）；「适应窗口」用它与视口尺寸求缩放。
/// 生成中的占位卡也要算进去，否则适配会把它挤出可视区。
pub fn content_box(layout: &Layout, spot: Option<&PendingSpot>) -> Option<(f32, f32, f32, f32)> {
    let (min_col, max_col, max_row) = bounds(layout, spot)?;
    let col_step = CARD_W + layout::COL_GAP;
    let row_step = CARD_H + layout::ROW_GAP;
    Some((
        PAD,
        row_step + PAD,
        (max_col - min_col) as f32 * col_step + CARD_W,
        (max_row - 1) as f32 * row_step + CARD_H,
    ))
}

/// 画布整体（含包围盒补偿与平移/缩放视口）。`state` 给选中 / 悬停与卡片动作。
/// 空白处按住左键拖动平移（`pan` 是内容层位移）；滚轮以光标为锚缩放（`zoom`）。
pub fn render(
    tree: &SessionNode,
    layout: &Layout,
    pal: &crate::theme::Palette,
    state: CanvasState<'_>,
    cx: &mut gpui::Context<super::ConversationView>,
) -> gpui::AnyElement {
    let CanvasState {
        selected,
        hovered,
        busy,
        retryable,
        branchable,
        pending,
        chapters,
        viewport: Viewport { pan, zoom, handle },
        grabbing,
    } = state;

    // 占位卡的位置：原地重试不新占一格（那一格就是失败卡自己）。
    // 布局已经把「生成中这一轮」预留进来（`layout.ghost`），这里只取坐标。
    let spot = pending
        .as_ref()
        .filter(|card| card.retrying.is_none())
        .and_then(|card| pending_spot::pending_spot(tree, layout, card.branch));

    let Some((min_col, max_col, max_row)) = bounds(layout, spot.as_ref()) else {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(pal.fg_dim)
            .text_size(theme::fs(theme::FS_MD))
            .child("还没有轮：点「开始第一节课」开讲，或在下方直接提问（会自动开一条支线）")
            .into_any_element();
    };

    let col_step = CARD_W + layout::COL_GAP;
    let row_step = CARD_H + layout::ROW_GAP;
    let content_w = ((max_col - min_col) as f32 * col_step + CARD_W + PAD * 2.0) * zoom;
    let content_h = (max_row as f32 * row_step + CARD_H + PAD * 2.0) * zoom;

    // 连线画布：垫在卡片/ chip 之下（先画的第一层）。内容坐标按 zoom 缩放后绘制。
    let mut link_data = links::drawn_links(layout, min_col, col_step, row_step);
    // 占位卡接在它将来落库的位置上：卡片一到就原地换人，链与叉都不变。
    if let Some(spot) = spot.as_ref() {
        if let Some((anchor, kind)) = &spot.anchor {
            if let Some(from) = layout.turns.iter().find(|placed| &placed.id == anchor) {
                link_data.push(links::ghost_link(
                    from, spot, kind, min_col, col_step, row_step,
                ));
            }
        }
    }
    // 折叠支线：分叉轮连到摘要卡；展开时摘要卡再链到第一张轮卡。
    link_data.extend(links::summary_links(layout, min_col, col_step, row_step));
    let connectors = links::connectors(link_data, zoom, pal.line, (LINE * zoom).max(0.6));

    let mut turns_by_id = HashMap::new();
    collect_turns(tree, &mut turns_by_id);

    // 章分隔：主干相邻两轮换了章，就在两卡之间的空隙画一条虚线（左右两条 + 章名）。
    // 只认主干（第 0 列）——支线是提问，不分章。旧会话没有台账时 chapters 为空，不画。
    let separators = separators::render(
        layout,
        &turns_by_id,
        chapters,
        row_step,
        content_w,
        zoom,
        pal,
    );

    // 折叠支线是一张摘要卡（不是浮在外面的小标签）：同一列、与轮卡同宽同高，
    // 点它展开/收起下面的轮卡。编号是支线的稳定身份，摘要卡上只出现这一次。
    let summaries: Vec<_> = layout
        .summaries
        .iter()
        .map(|summary| {
            let x = (summary.col - min_col) as f32 * col_step + PAD;
            let y = summary.row as f32 * row_step + PAD;
            summary_card(summary, x, y, zoom, pal, cx)
        })
        .collect();

    let cards = layout.turns.iter().map(|p| {
        let node = turns_by_id.get(&p.id);
        // 原地重试：失败卡就地变成生成中（同一轮续跑），不新占一格。
        if let Some(pending) = pending.as_ref() {
            if pending.retrying == Some(p.id.as_str()) {
                return generating_card(
                    &format!("turn-{}", p.id),
                    gpui::point(card_x(p, min_col, col_step), card_y(p, row_step)),
                    zoom,
                    pending.live,
                    None,
                    None,
                    pal,
                );
            }
        }
        let is_selected = selected == Some(p.id.as_str());
        // 主干（第 0 列）与支线靠**样式**区分，不写字：
        // 主干底色抬一档、左沿更粗（与 web 版 `.tcard--trunk` 同口径）。
        let is_trunk = p.col == 0;
        let picked: Option<SessionNode> = node.map(|n| (*n).clone());

        // 卡片动作（web `TurnCard` 的 hover 动作同一口径）：
        // - 主干轮「分支」：悬停才露出，以这一轮为基开一条支线；
        // - 最近失败的主干轮「重试本节」：常驻（web 版也常驻）。
        let branch_action = node
            .filter(|n| n.branch == TRUNK_ID)
            .and_then(|n| n.seq_end)
            .filter(|_| branchable && !busy && !is_selected && hovered == Some(p.id.as_str()))
            .map(|seq_end| {
                div()
                    .id(gpui::ElementId::Name(format!("branch-{}", p.id).into()))
                    .px(px(6.0 * zoom))
                    .py(px(1.0 * zoom))
                    .rounded(px(theme::RADIUS_SM * zoom))
                    .bg(pal.bg_raised)
                    .border_1()
                    .border_color(pal.line)
                    .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                    .text_color(pal.fg_dim)
                    .cursor_pointer()
                    .hover(|d| d.border_color(pal.accent).text_color(pal.fg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // 点按钮不算点卡：否则同时把明细抽屉切到这一轮。
                        cx.stop_propagation();
                        this.open_branch_at(None, Some(seq_end), cx);
                    }))
                    .child("分支")
            });
        let retry_action = (retryable == Some(p.id.as_str())).then(|| {
            div()
                .id(gpui::ElementId::Name(format!("retry-{}", p.id).into()))
                .px(px(6.0 * zoom))
                .py(px(1.0 * zoom))
                .rounded(px(theme::RADIUS_SM * zoom))
                .bg(pal.bg_raised)
                .border_1()
                .border_color(pal.warning)
                .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                .text_color(pal.warning)
                .cursor_pointer()
                .hover(|d| d.bg(pal.bg_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.retry_section(cx);
                }))
                .child("重试本节")
        });
        let has_retry = retry_action.is_some();
        let actions = h_flex()
            .absolute()
            .top(px(4.0 * zoom))
            .right(px(4.0 * zoom))
            .gap(px(4.0 * zoom))
            .when_some(branch_action, |d, action| d.child(action))
            .when_some(retry_action, |d, action| d.child(action));

        // 卡片首行：支线编号 + 过程入口（时长 · 步数 · 工具次数）+ 异常结束标签。
        // 轮号不显示（与 web 版同一决策）——它只作内部键与排序依据。
        let hint = node.and_then(|n| card_meta::step_hint(n));
        let end_tag = node.and_then(|n| card_meta::end_tag(n));
        // 布局会随新卡自动重排，位置不再能当身份用：支线卡带一个稳定的
        // 「分支 N」（编号来自 `br_N` 的开支线顺序，不随布局变化）。
        let branch_no = node
            .filter(|n| n.branch != TRUNK_ID)
            .and_then(|n| card_meta::branch_number(&n.branch));
        let meta = (branch_no.is_some() || hint.is_some() || end_tag.is_some()).then(|| {
            h_flex()
                .items_center()
                .gap(px(4.0 * zoom))
                .min_w_0()
                .when(has_retry, |d| d.pr(px(64.0 * zoom)))
                .when_some(branch_no, |d, number| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .px(px(4.0 * zoom))
                            .rounded(px(theme::RADIUS_XS * zoom))
                            .bg(pal.bg_hover)
                            .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                            .text_color(pal.info)
                            .child(format!("分支 {number}")),
                    )
                })
                .when_some(hint, |d, text| {
                    d.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                            .text_color(pal.fg_faint)
                            .child(text),
                    )
                })
                .when_some(end_tag, |d, tag| {
                    d.child(
                        div()
                            .px(px(4.0 * zoom))
                            .rounded(px(theme::RADIUS_XS * zoom))
                            .bg(pal.bg_hover)
                            .text_size(px(f32::from(theme::fs(theme::FS_XS)) * zoom))
                            .text_color(pal.warning)
                            .child(tag),
                    )
                })
        });

        // 用户那句只在真有的时候出现（主干的教学轮没有用户消息）。
        let user = node
            .and_then(|n| n.user.as_deref())
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let reply = node
            .and_then(|n| n.reply.as_deref())
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let hover_id = p.id.clone();

        div()
            .id(gpui::ElementId::Name(format!("turn-{}", p.id).into()))
            .absolute()
            .left(px(card_x(p, min_col, col_step) * zoom))
            .top(px(card_y(p, row_step) * zoom))
            .w(px(CARD_W * zoom))
            .h(px(CARD_H * zoom))
            .rounded(px(theme::RADIUS_MD * zoom))
            .bg(if is_trunk { pal.bg_raised } else { pal.bg_soft })
            .border_1()
            .border_color(pal.line)
            .border_l(px(if is_trunk { 4.0 } else { 3.0 } * zoom))
            .when(is_selected, |d| d.border_color(pal.accent))
            .cursor_pointer()
            .p(px(8.0 * zoom))
            .flex()
            .flex_col()
            .gap(px(4.0 * zoom))
            .overflow_hidden()
            .on_hover(cx.listener(move |this, is_hovered: &bool, _, cx| {
                this.set_card_hovered(&hover_id, *is_hovered, cx);
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(node) = &picked {
                    this.on_pick(node.clone(), cx);
                }
            }))
            .when_some(meta, |d, meta| d.child(meta))
            .when_some(user, |d, user| {
                d.child(
                    div()
                        .text_size(px(f32::from(theme::fs(theme::FS_SM)) * zoom))
                        .text_color(pal.fg)
                        .truncate()
                        .child(snippet(user, 36)),
                )
            })
            .child(
                div()
                    .text_size(px(f32::from(theme::fs(theme::FS_SM)) * zoom))
                    .text_color(pal.fg_dim)
                    .truncate()
                    .child(
                        reply
                            .map(|text| snippet(text, 72))
                            .unwrap_or_else(|| "（没有正文）".into()),
                    ),
            )
            .child(actions)
    });

    // 生成中的占位卡：新卡片从发出去那一刻就存在，落在它将来落库的那一格。
    // 点它 = 回到实时输出（其余卡片点了就切过去）。
    let ghost = pending.as_ref().zip(spot.as_ref()).map(|(card, spot)| {
        let x = (spot.col - min_col) as f32 * col_step + PAD;
        let y = spot.row as f32 * row_step + PAD;
        generating_card(
            GHOST_ID,
            gpui::point(x, y),
            zoom,
            card.live,
            card.live.user.as_deref(),
            card.live
                .branch
                .as_deref()
                .and_then(card_meta::branch_number),
            pal,
        )
        .on_click(cx.listener(|this, _, _, cx| this.ghost_clicked(cx)))
    });

    div()
        .id("conversation-canvas")
        .track_scroll(handle)
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .when(grabbing, |d| d.cursor_grabbing())
        .when(!grabbing, |d| d.cursor_grab())
        // 按住画布拖动 = 平移（与 web 版画布同手感）；滚轮 = 以光标为锚缩放。
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| this.pan_down(ev, cx)),
        )
        .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| this.pan_move(ev, cx)))
        .on_mouse_up(
            gpui::MouseButton::Left,
            cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| this.pan_up(ev, cx)),
        )
        .on_scroll(
            cx.listener(|this, ev: &gpui::ScrollEvent, window, cx| this.zoom_wheel(ev, window, cx)),
        )
        .child(
            // 内容层按 `pan` 平移：这点位移就是「拖动画布」，横竖都不受滚动范围限制。
            div()
                .absolute()
                .left(px(f32::from(pan.x)))
                .top(px(f32::from(pan.y)))
                .w(px(content_w))
                .h(px(content_h))
                .child(connectors)
                .children(separators)
                .children(summaries)
                .children(cards)
                .when_some(ghost, |d, ghost| d.child(ghost)),
        )
        .into_any_element()
}

/// 包围盒（列可为负；行从 1 起）。没有轮也没有占位卡 → None。
fn bounds(layout: &Layout, spot: Option<&PendingSpot>) -> Option<(i32, i32, u32)> {
    let mut min_col = i32::MAX;
    let mut max_col = i32::MIN;
    let mut max_row = 0u32;
    for p in &layout.turns {
        min_col = min_col.min(p.col);
        max_col = max_col.max(p.col);
        max_row = max_row.max(p.row);
    }
    for summary in &layout.summaries {
        min_col = min_col.min(summary.col);
        max_col = max_col.max(summary.col);
        max_row = max_row.max(summary.row);
    }
    // 生成中的那一格也要算进包围盒，否则「适应窗口」会把它挤出可视区。
    if let Some(ghost) = &layout.ghost {
        min_col = min_col.min(ghost.col);
        max_col = max_col.max(ghost.col);
        max_row = max_row.max(ghost.row);
    }
    if let Some(spot) = spot {
        min_col = min_col.min(spot.col);
        max_col = max_col.max(spot.col);
        max_row = max_row.max(spot.row);
    }
    (min_col != i32::MAX).then_some((min_col, max_col, max_row))
}

#[cfg(test)]
mod tests;
