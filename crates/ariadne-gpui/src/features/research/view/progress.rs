//! 右栏底部运行状态：收起是一条状态条，展开是浮层抽屉（阶段 + 进展日志）。
//!
//! 抽屉只盖对话、不挤压它；高度比例存在视图里，拖上边缘调整。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, Context, CursorStyle, Render, Window};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::shimmer::shimmer;
use super::ResearchView;
use crate::features::research::state::{running_stage, stage_label, StageStatus};
use crate::theme;

/// 收起时状态条高度（像素）。
pub const BAR_HEIGHT: f32 = 36.0;
/// 抽屉默认高度占右栏的比例。
pub const DEFAULT_RATIO: f32 = 0.42;
/// 抽屉可拖范围（占右栏比例）。
pub const MIN_RATIO: f32 = 0.20;
pub const MAX_RATIO: f32 = 0.75;

/// 拖抽屉上边缘的载荷。
pub struct ProgressDrag;
/// 拖拽时跟随指针的占位（1px，视觉上不喧宾夺主）。
pub struct ProgressDragDot;

impl Render for ProgressDragDot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(1.0)).h(px(1.0))
    }
}

/// 把任意原始高度比例夹到可拖范围。
pub fn clamp_ratio(raw: f32) -> f32 {
    raw.clamp(MIN_RATIO, MAX_RATIO)
}

impl ResearchView {
    /// 收起态：一行状态条，点一下展开抽屉。
    pub fn render_progress_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let label = progress_label(self);
        let label = if self.running {
            shimmer(
                "workspace-progress-bar-shimmer",
                format!("{label}…"),
                theme::fs(theme::FS_XS),
                pal.accent,
            )
            .flex_shrink_0()
            .into_any_element()
        } else {
            div()
                .flex_shrink_0()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.error)
                .child(label)
                .into_any_element()
        };
        let latest = self.notes.last().map(String::as_str).unwrap_or("等待进展…");
        h_flex()
            .id("workspace-progress-bar")
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .bg(pal.bg_soft)
            .border_t_1()
            .border_color(pal.line)
            .cursor_pointer()
            .hover(|this| this.bg(pal.bg_raised))
            .on_click(cx.listener(|this, _, _, cx| {
                this.progress_open = !this.progress_open;
                cx.notify();
            }))
            .child(label)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .truncate()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(latest.to_string()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(if self.progress_open {
                        "收起"
                    } else {
                        "展开"
                    }),
            )
            .into_any_element()
    }

    /// 展开态：浮在对话底部之上，顶部可拖高。
    pub fn render_progress_drawer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let stages = ariadne_pipeline::run::Stage::ALL
            .iter()
            .enumerate()
            .map(|(index, stage)| {
                let status = self.stages[index];
                let active = status == StageStatus::Running && self.running;
                let icon = match status {
                    // 正在跑的那一行不摆图标：让后面的浮光文字自己说话。
                    StageStatus::Running if active => {
                        div().w(px(12.0)).flex_shrink_0().into_any_element()
                    }
                    StageStatus::Running => div()
                        .w(px(12.0))
                        .flex_shrink_0()
                        .text_center()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.error)
                        .child("!")
                        .into_any_element(),
                    _ => div()
                        .w(px(12.0))
                        .flex_shrink_0()
                        .text_center()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(if status == StageStatus::Done {
                            pal.ok
                        } else {
                            pal.fg_faint
                        })
                        .child(status.dot())
                        .into_any_element(),
                };
                let label = if active {
                    shimmer(
                        format!("workspace-progress-stage-{index}"),
                        stage_label(*stage),
                        theme::fs(theme::FS_XS),
                        pal.accent,
                    )
                    .into_any_element()
                } else {
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(match status {
                            StageStatus::Running => pal.error,
                            StageStatus::Done => pal.fg,
                            StageStatus::Pending => pal.fg_faint,
                        })
                        .child(stage_label(*stage))
                        .into_any_element()
                };
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(icon)
                    .child(label)
                    .into_any_element()
            });

        v_flex()
            .size_full()
            .bg(pal.bg_raised)
            .border_t_1()
            .border_color(pal.line)
            .shadow_lg()
            .child(self.progress_grip(cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_1()
                    .px_4()
                    .pb_2()
                    .children(stages),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mx_4()
                    .mb_3()
                    .relative()
                    .child(
                        div()
                            .id("workspace-notes")
                            .size_full()
                            .p_2()
                            .rounded(px(theme::RADIUS_SM))
                            .bg(pal.bg_soft)
                            .overflow_y_scroll()
                            .track_scroll(&self.notes_scroll)
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .when(self.notes.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_color(pal.fg_faint)
                                        .child("阶段开始后，这里会出现进展。"),
                                )
                            })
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

    /// 抽屉上边缘：一条细抓手，上下拖动改高度。
    fn progress_grip(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        h_flex()
            .id("workspace-progress-grip")
            .h(px(10.0))
            .w_full()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeUpDown)
            .on_drag(ProgressDrag, |_, _, _, cx| cx.new(|_| ProgressDragDot))
            .child(div().w(px(36.0)).h(px(3.0)).rounded_full().bg(pal.line))
            .into_any_element()
    }

    pub fn set_progress_ratio(&mut self, raw: f32, cx: &mut Context<Self>) {
        let next = clamp_ratio(raw);
        if (next - self.progress_ratio).abs() > f32::EPSILON {
            self.progress_ratio = next;
            cx.notify();
        }
    }
}

/// 状态条上的当前阶段（阶段之间的空档也算「生成中」；已收尾则显示中止）。
fn progress_label(view: &ResearchView) -> &'static str {
    if !view.running {
        return "已中止";
    }
    running_stage(&view.stages)
        .map(stage_label)
        .unwrap_or("生成中")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawer_ratio_stays_in_the_draggable_range() {
        assert_eq!(clamp_ratio(0.0), MIN_RATIO);
        assert_eq!(clamp_ratio(1.0), MAX_RATIO);
        assert_eq!(clamp_ratio(0.5), 0.5);
    }
}
