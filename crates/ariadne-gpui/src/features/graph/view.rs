//! 图谱视图：快照的节点树铺成导图（根在左、一层一条竖带），肘形连线 + 节点卡。
//! 依赖边（跨树连线）的呈现随后补；点击节点进资料抽屉的动作随后接。

use std::collections::HashMap;

use ariadne_pipeline::db::Snapshot;
use gpui::prelude::*;
use gpui::{div, fill, px, Context, Window};
use gpui_kit::component::{v_flex, ActiveTheme as _};

use crate::features::graph::layout::{self, Layout, Placed, TreeNode};
use crate::{store, theme};

const CARD_W: f32 = 200.0;
const CARD_H: f32 = 44.0;
const PAD: f32 = 24.0;
/// 连线粗细。
const LINE: f32 = 1.5;

pub(crate) struct GraphView {
    snapshot: Option<Snapshot>,
    layout: Layout,
    /// 跨树依赖边数（连线呈现随后的 polish；先给个数）。
    cross_edges: usize,
    error: Option<String>,
    loading: bool,
}

impl GraphView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            snapshot: None,
            layout: Layout::default(),
            cross_edges: 0,
            error: None,
            loading: true,
        };
        this.spawn_load(cx);
        this
    }

    fn spawn_load(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            match store::latest_domain(&db_path) {
                Ok(domain) => {
                    let snap = store::snapshot(&db_path, &domain.id);
                    (snap.ok(), domain.title)
                }
                Err(_) => (None, String::new()),
            }
        });
        cx.spawn(async move |this, cx| {
            let (snapshot, _title) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match snapshot {
                    Some(snap) => {
                        this.cross_edges = snap.edges.len();
                        this.layout = build_layout(&snap);
                        this.snapshot = Some(snap);
                        this.error = None;
                    }
                    None => {
                        this.snapshot = None;
                        this.layout = Layout::default();
                        this.error = Some("库中还没有任何领域".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// 节点表 → parent_id 树 → tidy 布局。
fn build_layout(snap: &Snapshot) -> Layout {
    let mut by_id: HashMap<&str, &ariadne_pipeline::db::NodeRow> =
        HashMap::with_capacity(snap.nodes.len());
    for node in &snap.nodes {
        by_id.insert(node.id.as_str(), node);
    }
    // parent_id → 孩子表；挂不上的（父已删/环）挂到根层
    let mut children_of: HashMap<&str, Vec<&ariadne_pipeline::db::NodeRow>> = HashMap::new();
    let mut roots: Vec<&ariadne_pipeline::db::NodeRow> = Vec::new();
    for node in &snap.nodes {
        match node.parent_id.as_deref().and_then(|p| by_id.get(p)) {
            Some(_) => children_of
                .entry(node.parent_id.as_deref().unwrap())
                .or_default()
                .push(node),
            None => roots.push(node),
        }
    }
    fn build(
        node: &ariadne_pipeline::db::NodeRow,
        children_of: &HashMap<&str, Vec<&ariadne_pipeline::db::NodeRow>>,
    ) -> TreeNode {
        TreeNode {
            id: node.id.clone(),
            children: children_of
                .get(node.id.as_str())
                .map(|kids| kids.iter().map(|k| build(k, children_of)).collect())
                .unwrap_or_default(),
        }
    }
    let roots: Vec<TreeNode> = roots
        .iter()
        .map(|r| {
            let _ = by_id.get(r.id.as_str());
            build(r, &children_of)
        })
        .collect();
    layout::tidy_layout(&roots)
}

/// 肘形连线：父右缘 → 中缝 → 子左缘，三段轴对齐细条；跨树依赖边走直线
/// （`prereq` 用信息色，`related` 用灰）。端点对卡片中心的 y。
fn paint_connectors(
    bounds: gpui::Bounds<gpui::Pixels>,
    placed: Vec<Placed>,
    edges: Vec<(String, String, String)>,
    color: gpui::Hsla,
    prereq_color: gpui::Hsla,
    window: &mut Window,
) {
    // 画布内容坐标 → 窗口坐标：paint_path / paint_quad 收的是窗口坐标，
    // 不加画布原点整张线网会挪到左上（滚动偏移也在这个原点里）。
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let by_id: HashMap<&str, &Placed> = placed.iter().map(|p| (p.id.as_str(), p)).collect();
    let pos = |p: &Placed| (ox + p.x + PAD, oy + p.y + PAD);
    for p in &placed {
        let Some(parent) = p.parent.as_deref().and_then(|id| by_id.get(id)) else {
            continue;
        };
        let (px_, py) = pos(parent);
        let (cx_, cy) = pos(p);
        let start_x = px_ + CARD_W;
        let start_y = py + CARD_H / 2.0 - LINE / 2.0;
        let end_x = cx_;
        let end_y = cy + CARD_H / 2.0 - LINE / 2.0;
        let mid_x = (start_x + end_x) / 2.0;
        // 三段：横（父 → 中缝）、竖（上下取齐）、横（中缝 → 子）
        let segs = [
            gpui::Bounds::new(
                gpui::point(px(start_x.min(mid_x)), px(start_y)),
                gpui::size(px((mid_x - start_x).abs() + LINE), px(LINE)),
            ),
            gpui::Bounds::new(
                gpui::point(px(mid_x), px(start_y.min(end_y))),
                gpui::size(px(LINE), px((end_y - start_y).abs() + LINE)),
            ),
            gpui::Bounds::new(
                gpui::point(px(mid_x.min(end_x)), px(end_y)),
                gpui::size(px((end_x - mid_x).abs() + LINE), px(LINE)),
            ),
        ];
        for seg in segs {
            window.paint_quad(fill(seg, color));
        }
    }
    // 跨树依赖边：前置右缘 → 后继左缘，一条直线。
    for (pre, suc, kind) in &edges {
        let (Some(a), Some(b)) = (by_id.get(pre.as_str()), by_id.get(suc.as_str())) else {
            continue;
        };
        let (ax, ay) = pos(a);
        let (bx, by) = pos(b);
        let mut path = gpui::PathBuilder::stroke(px(LINE));
        path.move_to(gpui::point(px(ax + CARD_W), px(ay + CARD_H / 2.0)));
        path.line_to(gpui::point(px(bx), px(by + CARD_H / 2.0)));
        if let Ok(path) = path.build() {
            let color = if kind == "prereq" {
                prereq_color
            } else {
                color
            };
            window.paint_path(path, color);
        }
    }
}

impl Render for GraphView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        if let Some(err) = self.error.clone() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child(err)
                .into_any_element();
        }
        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取图谱中…")
                .into_any_element();
        }

        let count = self.layout.list.len();
        let header = v_flex().px_3().py_2().gap_0p5().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_dim)
                        .child(format!("{count} 节点 · {} 依赖边", self.cross_edges)),
                )
                .child(
                    div()
                        .id("refresh-graph")
                        .px_2()
                        .py_0p5()
                        .rounded(px(theme::RADIUS_SM))
                        .bg(pal.bg_soft)
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.accent)
                        .cursor_pointer()
                        .child("↻ 刷新")
                        .on_click(cx.listener(|this, _, _, cx| this.spawn_load(cx))),
                ),
        );

        if self.layout.list.is_empty() {
            return v_flex()
                .size_full()
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(pal.fg_dim)
                        .text_size(theme::fs(theme::FS_MD))
                        .child("还没有节点：先去「生成」跑一次"),
                )
                .into_any_element();
        }

        // 连线画布：布局坐标与边表搬进 paint 闭包（每帧重建，数据量小不心疼）。
        let connector_data = self.layout.list.clone();
        let edge_data: Vec<(String, String, String)> = self
            .snapshot
            .as_ref()
            .map(|s| {
                s.edges
                    .iter()
                    .map(|e| (e.pre_id.clone(), e.suc_id.clone(), e.kind.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let line_color = pal.fg_faint;
        let prereq_color = pal.info;
        let connectors = gpui::canvas(
            move |bounds: gpui::Bounds<gpui::Pixels>, _, _| bounds,
            move |bounds, _, window, _| {
                paint_connectors(
                    bounds,
                    connector_data,
                    edge_data,
                    line_color,
                    prereq_color,
                    window,
                )
            },
        )
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .size_full();

        let content_w = self.layout.width + CARD_W + PAD * 2.0;
        let content_h = self.layout.height + CARD_H + PAD * 2.0;
        let nodes: HashMap<String, Placed> = self
            .layout
            .list
            .iter()
            .map(|p| (p.id.clone(), p.clone()))
            .collect();
        let labels: HashMap<String, String> = self
            .snapshot
            .as_ref()
            .map(|s| {
                s.nodes
                    .iter()
                    .map(|n| (n.id.clone(), n.label.clone()))
                    .collect()
            })
            .unwrap_or_default();

        let cards = self.layout.list.iter().map(|p| {
            div()
                .absolute()
                .left(px(p.x + PAD))
                .top(px(p.y + PAD))
                .w(px(CARD_W))
                .h(px(CARD_H))
                .rounded(px(theme::RADIUS_SM))
                .bg(pal.bg_soft)
                .border_1()
                .border_color(pal.line)
                .flex()
                .items_center()
                .px_2()
                .overflow_hidden()
                .text_size(theme::fs(theme::FS_MD))
                .text_color(pal.fg)
                .child(labels.get(&p.id).cloned().unwrap_or_else(|| p.id.clone()))
        });
        let _ = nodes;

        div()
            .id("graph-canvas")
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
                    .children(cards),
            )
            .into_any_element()
    }
}
