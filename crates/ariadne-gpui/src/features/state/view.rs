//! 11 表读侧：一份快照铺成概览 + 节点 / 卡片 / 术语三个分区。
//! 「资料」抽屉与「状态」视图共用这一个实体；每类信息只有一个家。

use ariadne_pipeline::db::Snapshot;
use gpui::prelude::*;
use gpui::{div, px, Context, Render};
use gpui_kit::component::v_flex;

use crate::{store, theme};

pub(crate) struct SnapshotView {
    snapshot: Option<Snapshot>,
    error: Option<String>,
    loading: bool,
}

impl SnapshotView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self::reload_into(
            Self {
                snapshot: None,
                error: None,
                loading: true,
            },
            cx,
        )
    }

    fn reload_into(this: Self, cx: &mut Context<Self>) -> Self {
        let load = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            match store::latest_domain(&db_path) {
                Ok(domain) => {
                    let id = domain.id.clone();
                    Some((domain.id, store::snapshot(&db_path, &id)))
                }
                Err(_) => None,
            }
        });
        cx.spawn(async move |this_ent, cx| {
            let loaded = load.await;
            let _ = this_ent.update(cx, |this, cx| {
                this.loading = false;
                match loaded {
                    Some((_, Ok(snap))) => {
                        this.snapshot = Some(snap);
                        this.error = None;
                    }
                    Some((_, Err(e))) => this.error = Some(e),
                    None => this.error = Some("库中还没有任何领域".into()),
                }
                cx.notify();
            });
        })
        .detach();
        this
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
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::dark_warm();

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
                // 概览：一枚一个计数，不另设表
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .child(stat("节点", ov.node, &pal))
                    .child(stat("卡片", ov.card, &pal))
                    .child(stat("术语", ov.term, &pal))
                    .child(stat("来源", ov.source, &pal))
                    .child(stat("边", ov.edge, &pal))
                    .child(stat("路径记录", ov.path_entry, &pal))
                    .child(stat("行为信号", ov.behavior_signal, &pal)),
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
                div()
                    .px_3()
                    .py_0p5()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(pal.fg)
                    .when_some(t.definition.clone(), |d, def| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_dim)
                                .child(def),
                        )
                    })
                    .child(div().child(t.term.clone()))
            }))
            .into_any_element()
    }
}
