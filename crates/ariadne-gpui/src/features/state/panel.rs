//! 资料抽屉的头部：面包屑、概览计数、范围开关。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context};
use gpui_kit::component::h_flex;

use super::view::{Scope, ShowInMap, SnapshotView};
use crate::theme::{self, Palette};

impl SnapshotView {
    pub(super) fn render_header(&self, pal: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let breadcrumb = self
            .selected_node
            .as_deref()
            .and_then(|id| self.map.locate(id))
            .unwrap_or("全课程");
        let selected = self.selected_node.clone();

        h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .pt_3()
            .pb_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg)
                    .child(breadcrumb.to_string()),
            )
            .when_some(selected, |d, node_id| {
                d.child(
                    div()
                        .id("show-in-map")
                        .px_2()
                        .py_0p5()
                        .rounded(px(theme::RADIUS_SM))
                        .bg(pal.bg_soft)
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.accent)
                        .cursor_pointer()
                        .child("在地图中查看")
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(ShowInMap {
                                node_id: node_id.clone(),
                            });
                        })),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_stats(&self, pal: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(snap) = self.snapshot.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let ov = &snap.overview;
        h_flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_3()
            .py_2()
            .child(stat("节点", ov.node, pal))
            .child(stat("卡片", ov.card, pal))
            .child(stat("术语", ov.term, pal))
            .child(stat("来源", ov.source, pal))
            .child(stat("前置", ov.edge, pal))
            .child(stat("路径记录", ov.path_entry, pal))
            .child(stat("行为信号", ov.behavior_signal, pal))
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
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.spawn_load(cx))),
            )
            .into_any_element()
    }

    pub(super) fn render_scope(&self, pal: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let section_active = self.scope == Scope::Section;
        h_flex()
            .items_center()
            .gap_1()
            .px_3()
            .py_1()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child("范围"),
            )
            .child(scope_chip("本节", Scope::Section, section_active, pal, cx))
            .child(scope_chip("全部", Scope::All, !section_active, pal, cx))
            .into_any_element()
    }
}

fn scope_chip(
    label: &str,
    scope: Scope,
    active: bool,
    pal: &Palette,
    cx: &mut Context<SnapshotView>,
) -> impl IntoElement {
    div()
        .id(gpui::ElementId::Name(format!("scope-{label}").into()))
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .text_size(theme::fs(theme::FS_XS))
        .cursor_pointer()
        .when(active, |d| d.bg(pal.accent).text_color(pal.bg))
        .when(!active, |d| {
            d.bg(pal.bg_soft)
                .text_color(pal.fg_dim)
                .hover(|d| d.text_color(pal.fg))
        })
        .child(label.to_string())
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_scope(scope, cx)))
}

fn stat(label: &str, value: i64, pal: &Palette) -> gpui::Div {
    div()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_soft)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.fg_dim)
        .child(format!("{label} {value}"))
}

pub(super) fn title(text: impl Into<String>, pal: &Palette) -> gpui::Div {
    div()
        .px_3()
        .pt_3()
        .pb_1()
        .text_size(theme::fs(theme::FS_SM))
        .text_color(pal.fg_dim)
        .child(text.into())
}

pub(super) fn hint(text: impl Into<String>, pal: &Palette) -> gpui::Div {
    div()
        .px_3()
        .py_1()
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.fg_faint)
        .child(text.into())
}
