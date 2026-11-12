//! 章内页：节按阅读序铺开；只把「不显然」的前置写成文字 chip。
//!
//! 同章紧挨着的上一节由顺序本身说明，不再重复；跨章前置带章名，点一下跳到
//! 对应章。点节行才打开右侧资料。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::parts;
use super::view::GraphView;
use crate::course_map::{Chapter, Item, Prereq, Section};
use crate::theme::{self, Palette};

impl GraphView {
    pub(super) fn render_chapter(
        &self,
        chapter: &Chapter,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let mut line = format!("{} 节", chapter.section_count());
        if let Some(hint) = chapter.counts.hint() {
            line.push_str(" · ");
            line.push_str(&hint);
        }

        let header = h_flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(pal.line)
            .child(
                div()
                    .id("graph-back")
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.accent)
                    .cursor_pointer()
                    .child("← 全景")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_overview(cx))),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_LG))
                    .text_color(pal.fg)
                    .child(format!("第 {} 章 · {}", chapter.order, chapter.label)),
            )
            .child(parts::meta(line, &pal))
            .when(chapter.current, |d| d.child(parts::current_badge(&pal)))
            .child(div().flex_1())
            .child(self.refresh_button(cx));

        let body: gpui::AnyElement = if chapter.sections.is_empty() {
            div()
                .w_full()
                .py_8()
                .flex()
                .items_center()
                .justify_center()
                .child(parts::meta("这一章还没有节", &pal))
                .into_any_element()
        } else {
            v_flex()
                .id("graph-chapter-body")
                .w_full()
                .max_w(px(parts::CONTENT_MAX_W))
                .gap_2()
                .children(
                    chapter
                        .sections
                        .iter()
                        .map(|section| self.section_card(section, cx)),
                )
                .into_any_element()
        };

        v_flex()
            .size_full()
            .child(header)
            .child(
                div()
                    .id("graph-chapter-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_4()
                    .py_3()
                    .flex()
                    .justify_center()
                    .child(body),
            )
            .into_any_element()
    }

    fn section_card(&self, section: &Section, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let selected = self.selected.as_deref() == Some(section.id.as_str());
        let id = section.id.clone();

        v_flex()
            .id(gpui::ElementId::Name(
                format!("section-{}", section.id).into(),
            ))
            .w_full()
            .gap_1()
            .p_3()
            .rounded(px(theme::RADIUS_MD))
            .bg(if section.current {
                pal.bg_raised
            } else {
                pal.bg_soft
            })
            .border_1()
            .border_color(if selected { pal.accent } else { pal.line })
            .cursor_pointer()
            .hover(|d| d.bg(pal.bg_hover))
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(parts::status_badge(&section.lifecycle, &pal))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(theme::fs(theme::FS_BASE))
                            .text_color(pal.fg)
                            .child(section.label.clone()),
                    )
                    .when(section.current, |d| d.child(parts::current_badge(&pal)))
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(if selected { pal.accent } else { pal.fg_faint })
                            .child("资料 ›"),
                    ),
            )
            .when_some(
                prereq_line(&section.prereqs, &section.id, &pal, cx),
                |d, line| d.child(line),
            )
            .when(!section.items.is_empty(), |d| {
                d.child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .mt_1()
                        .pl(px(16.0))
                        .children(section.items.iter().map(|item| self.item_row(item, cx))),
                )
            })
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.select_section(id.clone(), cx)),
            )
            .into_any_element()
    }

    fn item_row(&self, item: &Item, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let selected = self.selected.as_deref() == Some(item.id.as_str());
        let id = item.id.clone();
        let indent = (item.depth - 3).max(1) as f32 * 16.0;

        v_flex()
            .id(gpui::ElementId::Name(format!("item-{}", item.id).into()))
            .w_full()
            .gap_1()
            .p_2()
            .ml(px(indent))
            .rounded(px(theme::RADIUS_SM))
            .bg(pal.bg_raised)
            .border_1()
            .border_color(if selected { pal.accent } else { pal.line })
            .cursor_pointer()
            .hover(|d| d.bg(pal.bg_hover))
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(parts::status_badge(&item.lifecycle, &pal))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.fg)
                            .child(item.label.clone()),
                    )
                    .when(item.current, |d| d.child(parts::current_badge(&pal)))
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(if selected { pal.accent } else { pal.fg_faint })
                            .child("资料 ›"),
                    ),
            )
            .when_some(prereq_line(&item.prereqs, &item.id, &pal, cx), |d, line| {
                d.child(line)
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.select_section(id.clone(), cx)
            }))
            .into_any_element()
    }
}

fn prereq_line(
    prereqs: &[Prereq],
    target_id: &str,
    pal: &Palette,
    cx: &mut Context<GraphView>,
) -> Option<gpui::AnyElement> {
    if prereqs.is_empty() {
        return None;
    }
    Some(
        h_flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(parts::meta("先学：", pal))
            .children(
                prereqs
                    .iter()
                    .map(|prereq| prereq_chip(prereq, target_id, pal, cx)),
            )
            .into_any_element(),
    )
}

fn prereq_chip(
    prereq: &Prereq,
    target_id: &str,
    pal: &Palette,
    cx: &mut Context<GraphView>,
) -> impl IntoElement {
    let id = prereq.id.clone();
    div()
        .id(gpui::ElementId::Name(
            format!("pre-{}-{}", prereq.id, target_id).into(),
        ))
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_raised)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(if prereq.external {
            pal.info
        } else {
            pal.accent
        })
        .cursor_pointer()
        .child(prereq.display())
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            this.focus_node(id.clone(), cx);
        }))
}
