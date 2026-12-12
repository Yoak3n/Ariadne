//! 回收站面板：撤下的节点 + 恢复。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, Context};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::super::ResearchView;
use crate::theme;

impl ResearchView {
    /// 回收站：撤下的节点列表 + 恢复。
    pub(super) fn trash_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let rows = self.trash.iter().map(|node| {
            let id = node.id.clone();
            h_flex()
                .id(gpui::ElementId::Name(format!("trash-{}", node.id).into()))
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_dim)
                        .child(node.label.clone()),
                )
                .child(
                    div()
                        .id(gpui::ElementId::Name(
                            format!("trash-restore-{}", node.id).into(),
                        ))
                        .px_2()
                        .py_0p5()
                        .rounded(px(theme::RADIUS_SM))
                        .bg(pal.bg_raised)
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.accent)
                        .cursor_pointer()
                        .child("恢复")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.restore_from_trash(id.clone(), cx);
                        })),
                )
        });
        v_flex()
            .id("framework-trash")
            .max_h(px(180.0))
            .overflow_y_scroll()
            .px_3()
            .py_2()
            .gap_1()
            .bg(pal.bg_soft)
            .border_b_1()
            .border_color(pal.line)
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(if self.trash.is_empty() {
                        "回收站是空的".to_string()
                    } else {
                        format!("回收站 · {} 个节点", self.trash.len())
                    }),
            )
            .children(rows)
            .into_any_element()
    }
}
