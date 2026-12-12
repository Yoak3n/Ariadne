//! 课程地图上的边 chip：前置（先学）与横向关联（相关）。
//!
//! 两种 chip 共用同一套渲染；颜色按语义区分，note 走原生 tooltip，
//! 点击只在地图内跳转（`focus_node`），不打开资料抽屉。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Hsla};
use gpui_kit::component::h_flex;
use gpui_kit::component::tooltip::Tooltip;

use super::parts;
use super::view::GraphView;
use crate::course_map::Link;
use crate::theme::{self, Palette};

/// 前置 chip 行；没有前置时返回 `None`。
pub(super) fn prereq_line(
    links: &[Link],
    target_id: &str,
    pal: &Palette,
    cx: &mut Context<GraphView>,
) -> Option<gpui::AnyElement> {
    link_line(
        "pre",
        "先学：",
        links,
        target_id,
        pal,
        cx,
        |link: &Link, pal: &Palette| {
            if link.external {
                pal.info
            } else {
                pal.accent
            }
        },
    )
}

/// 横向关联 chip 行；没有关联时返回 `None`。
pub(super) fn related_line(
    links: &[Link],
    target_id: &str,
    pal: &Palette,
    cx: &mut Context<GraphView>,
) -> Option<gpui::AnyElement> {
    link_line(
        "rel",
        "相关：",
        links,
        target_id,
        pal,
        cx,
        |_, pal: &Palette| pal.info,
    )
}

fn link_line(
    tag: &str,
    prefix: &str,
    links: &[Link],
    target_id: &str,
    pal: &Palette,
    cx: &mut Context<GraphView>,
    color: impl Fn(&Link, &Palette) -> Hsla,
) -> Option<gpui::AnyElement> {
    if links.is_empty() {
        return None;
    }
    Some(
        h_flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(parts::meta(prefix, pal))
            .children(
                links
                    .iter()
                    .map(|link| link_chip(tag, link, target_id, pal, cx, color(link, pal))),
            )
            .into_any_element(),
    )
}

fn link_chip(
    tag: &str,
    link: &Link,
    target_id: &str,
    pal: &Palette,
    cx: &mut Context<GraphView>,
    color: Hsla,
) -> gpui::AnyElement {
    let id = link.id.clone();
    let note = link.note.clone();
    let mut chip = div()
        .id(gpui::ElementId::Name(
            format!("{tag}-{}-{}", link.id, target_id).into(),
        ))
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_raised)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(color)
        .cursor_pointer()
        .child(link.display());
    if let Some(note) = note {
        chip = chip.tooltip(move |window, cx| Tooltip::new(note.clone()).build(window, cx));
    }
    chip.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        this.focus_node(id.clone(), cx);
    }))
    .into_any_element()
}
