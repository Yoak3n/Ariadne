//! 地图全景：7 张章卡按先学顺序竖排，点章进入。
//!
//! 章与章之间只用一条箭头连阅读序；跨章依赖不画线，缩成卡片上的一行小字。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::view::GraphView;
use super::{links, parts};
use crate::course_map::Chapter;
use crate::theme;

impl GraphView {
    pub(super) fn render_overview(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let total_sections: usize = self.map.chapters.iter().map(Chapter::section_count).sum();
        let header = h_flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(pal.line)
            .child(parts::meta(
                format!(
                    "{} 章 · {} 节 · {} 条前置",
                    self.map.chapters.len(),
                    total_sections,
                    self.map.prereq_total
                ),
                &pal,
            ))
            .child(div().flex_1())
            .child(self.edit_button(cx))
            .child(self.refresh_button(cx));

        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        for (idx, chapter) in self.map.chapters.iter().enumerate() {
            let selected = self
                .selected
                .as_deref()
                .and_then(|id| self.map.chapter_of(id))
                .map(|c| c.id == chapter.id)
                .unwrap_or(false);
            rows.push(self.chapter_card(chapter, selected, cx));
            if idx + 1 < self.map.chapters.len() {
                rows.push(connector(&pal).into_any_element());
            }
        }

        let body: gpui::AnyElement = if self.map.chapters.is_empty() {
            div()
                .w_full()
                .py_8()
                .flex()
                .items_center()
                .justify_center()
                .child(parts::meta("还没有节点：先去「生成」跑一次", &pal))
                .into_any_element()
        } else {
            v_flex()
                .id("graph-overview")
                .w_full()
                .max_w(px(parts::CONTENT_MAX_W))
                .gap_1()
                .children(rows)
                .into_any_element()
        };

        v_flex()
            .size_full()
            .child(header)
            .child(
                div()
                    .id("graph-overview-scroll")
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

    fn chapter_card(
        &self,
        chapter: &Chapter,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let id = chapter.id.clone();
        let mut line = format!("{} 节", chapter.section_count());
        if let Some(hint) = chapter.counts.hint() {
            line.push_str(" · ");
            line.push_str(&hint);
        }
        let cross = (!chapter.cross_from.is_empty()).then(|| {
            let chapters = chapter
                .cross_from
                .iter()
                .map(|order| format!("第 {order} 章"))
                .collect::<Vec<_>>()
                .join("、");
            format!("跨章前置：{chapters}")
        });

        h_flex()
            .id(gpui::ElementId::Name(
                format!("chapter-{}", chapter.id).into(),
            ))
            .w_full()
            .items_center()
            .gap_3()
            .p_3()
            .rounded(px(theme::RADIUS_MD))
            .bg(if chapter.current {
                pal.bg_raised
            } else {
                pal.bg_soft
            })
            .border_1()
            .border_color(if selected || chapter.current {
                pal.accent
            } else {
                pal.line
            })
            .cursor_pointer()
            .hover(|d| d.bg(pal.bg_hover))
            .child(
                div()
                    .w(px(34.0))
                    .h(px(34.0))
                    .rounded(px(theme::RADIUS_LG))
                    .bg(if chapter.current {
                        pal.accent
                    } else {
                        pal.bg_raised
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(if chapter.current { pal.bg } else { pal.accent })
                    .child(chapter.order.to_string()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_size(theme::fs(theme::FS_LG))
                                    .text_color(pal.fg)
                                    .child(chapter.label.clone()),
                            )
                            .when(chapter.current, |d| d.child(parts::current_badge(&pal))),
                    )
                    .child(parts::meta(line, &pal))
                    .when_some(cross, |d, text| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.info)
                                .child(text),
                        )
                    })
                    .when_some(
                        links::related_line(&chapter.related, &chapter.id, &pal, cx),
                        |d, line| d.child(line),
                    ),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_LG))
                    .text_color(pal.fg_faint)
                    .child("›"),
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.open_chapter(id.clone(), cx)),
            )
            .into_any_element()
    }
}

fn connector(pal: &theme::Palette) -> gpui::Div {
    h_flex().w_full().gap_3().pl(px(12.0)).child(
        div()
            .w(px(34.0))
            .flex()
            .justify_center()
            .text_size(theme::fs(theme::FS_SM))
            .text_color(pal.fg_faint)
            .child("↓"),
    )
}
