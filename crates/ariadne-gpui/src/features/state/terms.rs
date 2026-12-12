//! 资料抽屉的术语区：别名 + 提及反链。
//!
//! 术语可见性由 [`super::mentions::terms_in_scope`] 决定（锚点在子树或有提及
//! 落在子树）；这里只做呈现与事件接线。提及 chip 点击走 `ShowInMap`，
//! 复用壳已有的「在地图中查看」路径，不新增应用级事件。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};

use ariadne_pipeline::db::{TermMentionRow, TermRow};

use super::mentions;
use super::panel::{hint, title};
use super::sections::{empty_text, scope_label};
use super::view::{ShowInMap, SnapshotView};
use crate::theme::{self, Palette};

/// 一行最多摆几个提及 chip，其余折成 `+N`。
const MAX_MENTION_CHIPS: usize = 3;

impl SnapshotView {
    pub(super) fn render_terms(&self, pal: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(snap) = self.snapshot.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let keep = self.keep_set();
        let terms = mentions::terms_in_scope(&snap.terms, &self.mentions, keep.as_ref());

        v_flex()
            .w_full()
            .child(title(format!("术语（{}）", scope_label(self.scope)), pal))
            .when(terms.is_empty(), |d| {
                d.child(hint(empty_text("术语", self), pal))
            })
            .children(
                terms
                    .iter()
                    .map(|term| self.term_row(term, keep.as_ref(), pal, cx)),
            )
            .into_any_element()
    }

    fn term_row(
        &self,
        term: &TermRow,
        keep: Option<&std::collections::HashSet<&str>>,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let name = term.term.clone();
        let anchored = mentions::anchored_in_scope(term, keep);
        let current = self.selected_node.as_deref();
        let found = mentions::mentions_for(&term.id, &self.mentions, keep, current);

        let mut row = div()
            .id(gpui::ElementId::Name(format!("term-{}", term.id).into()))
            .px_3()
            .py_0p5()
            .cursor_pointer()
            .text_size(theme::fs(theme::FS_MD))
            .text_color(pal.accent);

        if let Some(definition) = term.definition.clone() {
            row = row.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(definition),
            );
        }
        row = row.child(div().child(name.clone()));

        if !term.aliases.is_empty() {
            row = row.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(format!("又称：{}", term.aliases.join("、"))),
            );
        }
        if !anchored {
            row = row.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.info)
                    .child("本节提到"),
            );
        }
        if !found.is_empty() {
            row = row.child(self.mention_line(term, &found, pal, cx));
        }

        row.on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| this.ask_term(name.clone(), cx)),
        )
        .into_any_element()
    }

    fn mention_line(
        &self,
        term: &TermRow,
        found: &[&TermMentionRow],
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        h_flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child("出现在："),
            )
            .children(
                found
                    .iter()
                    .take(MAX_MENTION_CHIPS)
                    .map(|mention| self.mention_chip(term, mention, pal, cx)),
            )
            .when(found.len() > MAX_MENTION_CHIPS, |d| {
                d.child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_faint)
                        .child(format!("+{}", found.len() - MAX_MENTION_CHIPS)),
                )
            })
            .into_any_element()
    }

    fn mention_chip(
        &self,
        term: &TermRow,
        mention: &TermMentionRow,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let breadcrumb = mention
            .node_id
            .as_deref()
            .and_then(|node_id| self.map.locate(node_id));
        let tooltip = mentions::chip_tooltip(mention, breadcrumb);
        let label = mentions::chip_label(mention);
        let mut chip = div()
            .id(gpui::ElementId::Name(
                format!(
                    "term-mention-{}-{}-{}",
                    term.id, mention.host_kind, mention.host_id
                )
                .into(),
            ))
            .px_2()
            .py_0p5()
            .rounded(px(theme::RADIUS_SM))
            .bg(pal.bg_raised)
            .text_size(theme::fs(theme::FS_XS))
            .text_color(pal.info)
            .child(label)
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));

        if let Some(node_id) = mention.node_id.clone() {
            chip = chip
                .cursor_pointer()
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(ShowInMap {
                        node_id: node_id.clone(),
                    });
                }));
        }
        chip.into_any_element()
    }
}
