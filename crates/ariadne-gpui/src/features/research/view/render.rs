//! 这一帧的界面：起跑条 / 参考资料 / 状态行 / 阶段清单 / 进展日志。
//! 拆自 `view.rs`（超 300 行软限）；子模块可见父模块私有字段。

use ariadne_pipeline::run::Stage;
use gpui::prelude::*;
use gpui::{div, px, Context, Div, IntoElement, Window};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
use gpui_kit::component::{v_flex, ActiveTheme as _};

use super::{ResearchView, StageStatus};
use crate::theme;

impl Render for ResearchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        let status_line = if self.running {
            div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.accent)
                .child("生成中…")
        } else if let Some(finished) = &self.finished {
            match finished {
                Ok(msg) => div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.ok)
                    .child(msg.clone()),
                Err(msg) => div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.error)
                    .child(msg.clone()),
            }
        } else {
            div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .child("六阶段：消歧 → 研究计划 → 检索执行 → 构建 → 分章规格 → 交付")
        };

        v_flex()
            .size_full()
            .child(self.controls(cx))
            .child(self.reference_controls(cx))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(status_line),
            )
            .child(
                v_flex()
                    .px_3()
                    .gap_1()
                    .children((0..Stage::ALL.len()).map(|idx| self.stage_line(idx, &pal))),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mx_3()
                    .my_2()
                    // 滚动条常显：长日志可直接拖，不用先滚一下才看得见。
                    .relative()
                    .child(
                        div()
                            .id("research-log")
                            .size_full()
                            .p_2()
                            .rounded(px(theme::RADIUS_MD))
                            .bg(pal.bg_soft)
                            .overflow_y_scroll()
                            .track_scroll(&self.log_scroll)
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .children(
                                // 最新在上，直接可读；不用追滚动。
                                self.log.iter().rev().map(|line| div().child(line.clone())),
                            ),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::new(&self.log_scroll)
                                .id("research-log-scrollbar")
                                .axis(ScrollbarAxis::Vertical)
                                .mode(ScrollbarMode::Always)
                                .viewport_from_layout(),
                        ),
                    ),
            )
    }
}

impl ResearchView {
    /// 一行阶段清单：● 状态色 + 中文阶段名。
    fn stage_line(&self, idx: usize, pal: &theme::Palette) -> Div {
        let stage = Stage::ALL[idx];
        let (dot, color) = match self.stages[idx] {
            StageStatus::Pending => ("○", pal.fg_faint),
            StageStatus::Running => ("●", pal.accent),
            StageStatus::Done => ("●", pal.ok),
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .text_size(theme::fs(theme::FS_MD))
            .text_color(color)
            .child(format!("{dot} {}", stage_label(stage)))
    }
}

/// 阶段中文名（词表在 pipeline，呈现名在这层）。
fn stage_label(stage: Stage) -> &'static str {
    match stage {
        Stage::Disambiguate => "消歧",
        Stage::Plan => "研究计划",
        Stage::Investigate => "检索执行",
        Stage::Build => "构建",
        Stage::Spec => "分章规格",
        Stage::Deliver => "交付",
    }
}
