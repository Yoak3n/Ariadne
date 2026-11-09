//! 11 表读侧：一份快照铺成概览 + 节点 / 卡片 / 术语 / 本节材料分区。
//! 「资料」抽屉与「状态」视图共用这一个实体；每类信息只有一个家。
//! 点开材料发 [`MaterialSelected`] 事件，壳切到阅读窗。

use ariadne_pipeline::db::{DomainRow, MaterialRow, Snapshot};
use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, EventEmitter, Render};
use gpui_kit::component::{v_flex, ActiveTheme as _};

use crate::features::state::reader::MaterialSelected;
use crate::{store, theme};

/// 抽屉里点开的术语（壳切会话并自动追问）。
#[derive(Debug, Clone)]
pub(crate) struct TermAsked {
    pub term: String,
}

pub(crate) struct SnapshotView {
    domain: Option<DomainRow>,
    snapshot: Option<Snapshot>,
    materials: Vec<MaterialRow>,
    error: Option<String>,
    loading: bool,
}

impl EventEmitter<MaterialSelected> for SnapshotView {}
impl EventEmitter<TermAsked> for SnapshotView {}

impl SnapshotView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            domain: None,
            snapshot: None,
            materials: Vec::new(),
            error: None,
            loading: true,
        };
        this.spawn_load(cx);
        this
    }

    /// 起一次后台载入（首帧与「刷新」共用）。
    fn spawn_load(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        let load = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            let domain = store::latest_domain(&db_path).ok()?;
            let snapshot = store::snapshot(&db_path, &domain.id);
            // 本节材料：当前位置节点的 node_source 投影；没有当前位置就空着。
            let materials = snapshot
                .as_ref()
                .ok()
                .and_then(|s| s.current_node_id.clone())
                .map(|node_id| {
                    store::materials_of_node(&db_path, &domain.id, &node_id).unwrap_or_default()
                })
                .unwrap_or_default();
            Some((domain, snapshot, materials))
        });
        cx.spawn(async move |this_ent, cx| {
            let loaded = load.await;
            let _ = this_ent.update(cx, |this, cx| {
                this.loading = false;
                match loaded {
                    Some((domain, Ok(snap), materials)) => {
                        this.domain = Some(domain);
                        this.snapshot = Some(snap);
                        this.materials = materials;
                        this.error = None;
                    }
                    Some((_, Err(e), _)) => this.error = Some(e),
                    None => this.error = Some("库中还没有任何领域".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 术语 chip 点击：发事件让壳切会话并自动追问（壳接线）。
    pub(crate) fn ask_term(&mut self, term: String, cx: &mut Context<Self>) {
        cx.emit(TermAsked { term });
    }

    fn open_material(&mut self, source_path: String, cx: &mut Context<Self>) {
        let Some(domain) = self.domain.as_ref() else {
            return;
        };
        let Some(snap) = self.snapshot.as_ref() else {
            return;
        };
        cx.emit(MaterialSelected {
            domain: snap
                .domain_name
                .clone()
                .unwrap_or_else(|| domain.name.clone()),
            course_dir: domain.course_dir.clone(),
            title: source_path
                .rsplit('/')
                .next()
                .unwrap_or(&source_path)
                .to_string(),
            source_path,
        });
    }
}

/// 概览一枚计数。
fn stat(label: &str, value: i64, pal: &theme::Palette) -> gpui::Div {
    div()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_soft)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.fg_dim)
        .child(format!("{label} {value}"))
}

/// 一个分区标题。
fn section(title: &str, pal: &theme::Palette) -> gpui::Div {
    div()
        .px_3()
        .pt_3()
        .pb_1()
        .text_size(theme::fs(theme::FS_SM))
        .text_color(pal.fg_dim)
        .child(title.to_string())
}

impl Render for SnapshotView {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        if let Some(err) = self.error.clone() {
            return div()
                .size_full()
                .p_4()
                .text_color(pal.error)
                .text_size(theme::fs(theme::FS_SM))
                .child(err)
                .into_any_element();
        }
        if self.loading {
            return div()
                .size_full()
                .p_4()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_SM))
                .child("读取状态库中…")
                .into_any_element();
        }
        let Some(snap) = self.snapshot.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let ov = &snap.overview;

        v_flex()
            .id("snapshot-view")
            .size_full()
            .overflow_y_scroll()
            .child(
                // 概览：一枚一个计数，不另设表；末尾挂刷新（生成完成后看新图谱用）
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .child(stat("节点", ov.node, &pal))
                    .child(stat("卡片", ov.card, &pal))
                    .child(stat("术语", ov.term, &pal))
                    .child(stat("来源", ov.source, &pal))
                    .child(stat("边", ov.edge, &pal))
                    .child(stat("路径记录", ov.path_entry, &pal))
                    .child(stat("行为信号", ov.behavior_signal, &pal))
                    .child(
                        div()
                            .id("refresh-state")
                            .px_2()
                            .py_0p5()
                            .rounded(px(theme::RADIUS_SM))
                            .bg(pal.bg_soft)
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.accent)
                            .cursor_pointer()
                            .child("↻ 刷新")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.spawn_load(cx);
                            })),
                    ),
            )
            .child(section("节点", &pal))
            .children(snap.nodes.iter().map(|n| {
                div()
                    .px_3()
                    .py_0p5()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(pal.fg)
                    .child(format!(
                        "{}{}",
                        "　".repeat(n.depth.max(0) as usize),
                        n.label
                    ))
            }))
            .child(section("卡片", &pal))
            .children(snap.cards.iter().map(|c| {
                v_flex()
                    .px_3()
                    .py_1()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.fg)
                            .child(c.concept.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(c.one_line.clone()),
                    )
            }))
            .child(section("术语", &pal))
            .children(snap.terms.iter().map(|t| {
                let term = t.term.clone();
                div()
                    .id(gpui::ElementId::Name(format!("term-{}", t.id).into()))
                    .px_3()
                    .py_0p5()
                    .cursor_pointer()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(pal.accent)
                    .when_some(t.definition.clone(), |d, def| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_dim)
                                .child(def),
                        )
                    })
                    .child(div().child(term.clone()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.ask_term(term.clone(), cx);
                    }))
            }))
            .child(section("本节材料", &pal))
            .children(self.materials.iter().map(|m| {
                let clickable = m.path.is_some();
                let row = div()
                    .px_3()
                    .py_1()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(if clickable { pal.accent } else { pal.fg_dim })
                    .child(match (&m.path, &m.locator) {
                        (Some(_), Some(loc)) => format!("{} · {}", m.title, loc),
                        _ => m.title.clone(),
                    });
                match (m.path.clone(), clickable) {
                    (Some(path), true) => row
                        .id(gpui::ElementId::Name(format!("mat-{}", m.source_id).into()))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.open_material(path.clone(), cx);
                        }))
                        .into_any_element(),
                    _ => {
                        // 网页来源没有文件正文：给 snippet 兜底，不装能点。
                        div()
                            .px_3()
                            .py_1()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_faint)
                            .child(m.snippet.clone().unwrap_or_else(|| m.title.clone()))
                            .into_any_element()
                    }
                }
            }))
            .into_any_element()
    }
}
