//! 资料抽屉的内容分区：卡片 / 术语 / 材料。
//!
//! 卡片与术语按选中节的子树过滤（`Scope::Section`），也可以切到全课程；
//! 材料始终是选中节（含条目）的，不再一次列全库。

use std::collections::HashSet;

use ariadne_pipeline::db::{CardRow, MaterialRow, TermRow};
use gpui::prelude::*;
use gpui::{div, ClickEvent, Context};
use gpui_kit::component::{h_flex, v_flex};

use super::panel::{hint, title};
use super::view::{Scope, SnapshotView};
use crate::theme::{self, Palette};

impl SnapshotView {
    pub(super) fn render_cards(&self, pal: &Palette) -> gpui::AnyElement {
        let Some(snap) = self.snapshot.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let keep = self.keep_set();
        let cards: Vec<&CardRow> = snap
            .cards
            .iter()
            .filter(|card| match &keep {
                Some(keep) => card
                    .anchor_node_id
                    .as_deref()
                    .map(|id| keep.contains(id))
                    .unwrap_or(false),
                None => true,
            })
            .collect();

        v_flex()
            .w_full()
            .child(title(format!("卡片（{}）", scope_label(self.scope)), pal))
            .when(cards.is_empty(), |d| {
                d.child(hint(empty_text("卡片", self), pal))
            })
            .children(cards.iter().map(|card| {
                v_flex()
                    .px_3()
                    .py_1()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.fg)
                            .child(card.concept.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(card.one_line.clone()),
                    )
            }))
            .into_any_element()
    }

    pub(super) fn render_terms(&self, pal: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(snap) = self.snapshot.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let keep = self.keep_set();
        let terms: Vec<&TermRow> = snap
            .terms
            .iter()
            .filter(|term| match &keep {
                Some(keep) => term
                    .node_id
                    .as_deref()
                    .map(|id| keep.contains(id))
                    .unwrap_or(false),
                None => true,
            })
            .collect();

        v_flex()
            .w_full()
            .child(title(format!("术语（{}）", scope_label(self.scope)), pal))
            .when(terms.is_empty(), |d| {
                d.child(hint(empty_text("术语", self), pal))
            })
            .children(terms.iter().map(|term| {
                let name = term.term.clone();
                div()
                    .id(gpui::ElementId::Name(format!("term-{}", term.id).into()))
                    .px_3()
                    .py_0p5()
                    .cursor_pointer()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(pal.accent)
                    .when_some(term.definition.clone(), |d, def| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_dim)
                                .child(def),
                        )
                    })
                    .child(div().child(name.clone()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.ask_term(name.clone(), cx)
                    }))
            }))
            .into_any_element()
    }

    pub(super) fn render_materials(
        &self,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let empty = if self.selected_node.is_none() {
            "没有选中节"
        } else {
            "本节还没有材料"
        };
        v_flex()
            .w_full()
            .child(title("本节材料", pal))
            .when(self.materials_loading, |d| {
                d.child(hint("读取材料中…", pal))
            })
            .when(!self.materials_loading && self.materials.is_empty(), |d| {
                d.child(hint(empty, pal))
            })
            .children(
                self.materials
                    .iter()
                    .enumerate()
                    .map(|(idx, material)| material_row(idx, material, pal, cx)),
            )
            .into_any_element()
    }

    /// `Scope::Section` 时返回选中节子树的 id 集；`All` 返回 None（不过滤）。
    fn keep_set(&self) -> Option<HashSet<&str>> {
        (self.scope == Scope::Section).then(|| self.subtree.iter().map(String::as_str).collect())
    }
}

/// 一行材料：本地正文进面板阅读窗；只有网址时跳系统浏览器。
///
/// 读盘路径规则与教学 / 检查线同源（[`MaterialRow::local_rel_path`]）；
/// 没有本地正文也没有网址的来源保持静态，不给假的可点暗示。
fn material_row(
    index: usize,
    material: &MaterialRow,
    pal: &Palette,
    cx: &mut Context<SnapshotView>,
) -> gpui::AnyElement {
    let local = material.local_rel_path();
    let url = material.url.clone().filter(|url| !url.trim().is_empty());
    let openable = local.is_some() || url.is_some();
    // 定位优先，其次抓取摘要，最后网址——总得给一行「这是哪份材料」的线索。
    let subtitle = material
        .locator
        .clone()
        .or_else(|| material.snippet.clone())
        .or_else(|| url.clone());
    // 本地正文 → 面板内阅读；纯网址 → 外部浏览器。两种都可点，箭头区分去向。
    let marker = if local.is_some() { "›" } else { "↗" };
    let hover_bg = pal.bg_soft;
    let title_color = if openable { pal.accent } else { pal.fg_dim };

    let row = v_flex()
        .id(gpui::ElementId::Name(format!("mat-{index}").into()))
        .px_3()
        .py_1()
        .gap_0p5()
        .child(
            h_flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(theme::fs(theme::FS_MD))
                        .text_color(title_color)
                        .child(material.title.clone()),
                )
                .when(openable, |d| {
                    d.child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_faint)
                            .child(marker),
                    )
                }),
        )
        .when_some(subtitle, |d, text| {
            d.child(
                div()
                    .truncate()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(text),
            )
        });

    match (local, url) {
        (Some(path), url) => {
            let title = material.title.clone();
            row.cursor_pointer()
                .hover(move |d| d.bg(hover_bg))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.open_material(title.clone(), path.clone(), url.clone(), cx);
                }))
                .into_any_element()
        }
        (None, Some(url)) => row
            .cursor_pointer()
            .hover(move |d| d.bg(hover_bg))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.open_url(&url);
            }))
            .into_any_element(),
        (None, None) => row.into_any_element(),
    }
}

fn scope_label(scope: Scope) -> &'static str {
    match scope {
        Scope::Section => "本节",
        Scope::All => "全部",
    }
}

fn empty_text(kind: &str, view: &SnapshotView) -> String {
    if view.selected_node.is_none() {
        "还没选中节，先在地图里点一节".to_string()
    } else if view.scope == Scope::Section {
        format!("本节还没有{kind}")
    } else {
        format!("还没有{kind}")
    }
}
