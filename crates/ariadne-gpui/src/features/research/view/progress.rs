//! 右栏下半：阶段清单 + 进展日志。

use gpui::prelude::*;
use gpui::{div, AnyElement, Context};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
use gpui_kit::component::{v_flex, ActiveTheme as _};

use super::ResearchView;
use crate::features::research::state::{stage_label, StageStatus};
use crate::theme;

impl ResearchView {
    pub(super) fn render_progress(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let stages = ariadne_pipeline::run::Stage::ALL
            .iter()
            .enumerate()
            .map(|(index, stage)| {
                let status = self.stages[index];
                let color = match status {
                    StageStatus::Pending => pal.fg_faint,
                    StageStatus::Running => pal.accent,
                    StageStatus::Done => pal.ok,
                };
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(color)
                    .child(format!("{} {}", status.dot(), stage_label(*stage)))
            });
        v_flex()
            .size_full()
            .px_4()
            .py_2()
            .gap_2()
            .child(v_flex().gap_1().children(stages))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("workspace-notes")
                            .size_full()
                            .p_2()
                            .rounded(gpui::px(theme::RADIUS_SM))
                            .bg(pal.bg_soft)
                            .overflow_y_scroll()
                            .track_scroll(&self.notes_scroll)
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .children(
                                self.notes
                                    .iter()
                                    .rev()
                                    .map(|line| div().child(line.clone())),
                            ),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::new(&self.notes_scroll)
                                .id("workspace-notes-scrollbar")
                                .axis(ScrollbarAxis::Vertical)
                                .mode(ScrollbarMode::Always)
                                .viewport_from_layout(),
                        ),
                    ),
            )
            .into_any_element()
    }
}
