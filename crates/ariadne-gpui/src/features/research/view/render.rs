//! 工作台主布局：顶条 + 左框架画布 / 右对话与进度。
//!
//! 一屏一主区：左框架、右对话，中间一条竖线；不新增常驻全局栏。

use gpui::prelude::*;
use gpui::{
    div, px, relative, AnyElement, AppContext, Context, CursorStyle, DragMoveEvent, IntoElement,
    Render, Window,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::progress::{ProgressDrag, BAR_HEIGHT};
use super::shimmer::shimmer;
use super::ResearchView;
use crate::features::research::state::Phase;
use crate::theme;

/// 分隔条拖拽的载荷（只做标记，不带数据）。
struct PaneDrag;

/// 拖拽时跟随指针的占位（1px，视觉上不喧宾夺主）。
struct DragDot;

impl Render for DragDot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(1.0)).h(px(1.0))
    }
}

impl Render for ResearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        if self.loading {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取课程中…")
                .into_any_element();
        }

        v_flex()
            .size_full()
            .child(self.header(cx))
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .px_4()
                        .py_1()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.error)
                        .child(error),
                )
            })
            .child(
                h_flex()
                    .id("workspace-root")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_drag_move::<PaneDrag>(cx.listener(
                        |this, event: &DragMoveEvent<PaneDrag>, _, cx| {
                            let width = f32::from(event.bounds.size.width);
                            if width <= 0.0 {
                                return;
                            }
                            let ratio = (f32::from(event.event.position.x)
                                - f32::from(event.bounds.origin.x))
                                / width;
                            this.set_left_ratio(ratio, cx);
                        },
                    ))
                    .when(!self.framework_collapsed, |this| {
                        this.child(
                            div()
                                .w(relative(self.left_ratio))
                                .flex_shrink_0()
                                .h_full()
                                .border_r_1()
                                .border_color(pal.line)
                                .child(self.left_pane(window, cx)),
                        )
                    })
                    .when(!self.framework_collapsed, |this| {
                        this.child(
                            div()
                                .id("workspace-split")
                                .w(px(5.0))
                                .h_full()
                                .flex_shrink_0()
                                .bg(pal.line)
                                .cursor(CursorStyle::ResizeLeftRight)
                                .hover(|d| d.bg(pal.accent))
                                .on_drag(PaneDrag, |_, _, _, cx| cx.new(|_| DragDot)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.right_pane(window, cx)),
                    ),
            )
            .into_any_element()
    }
}

impl ResearchView {
    /// 拖分隔条：改左栏占工作台宽度的比例（0.25–0.7），与会话视图同手感。
    fn set_left_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        let next = ratio.clamp(0.25, 0.7);
        if (next - self.left_ratio).abs() > f32::EPSILON {
            self.left_ratio = next;
            cx.notify();
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let phase = if self.completion_running {
            "修改方案生成中"
        } else if self.fill_running {
            "补规格中"
        } else if self.phase == Phase::Running && !self.running {
            "已中止"
        } else {
            match self.phase {
                Phase::Intake => "入口",
                Phase::Grill => "澄清",
                Phase::Running => "生成中",
                Phase::Review => "复核",
            }
        };
        let phase_color = if self.phase == Phase::Running && !self.running {
            pal.error
        } else {
            pal.fg_dim
        };
        let course = self
            .current
            .as_ref()
            .map(|domain| domain.title.clone())
            .or_else(|| self.draft.as_ref().map(|draft| draft.title.clone()))
            .unwrap_or_else(|| "未命名课程".to_string());
        let meta = format!("{course} · {phase}");
        let meta_element = if self.busy() {
            shimmer(
                "workspace-header-shimmer",
                meta,
                theme::fs(theme::FS_XS),
                pal.fg_dim,
            )
            .min_w_0()
            .truncate()
            .into_any_element()
        } else {
            div()
                .min_w_0()
                .overflow_hidden()
                .truncate()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(phase_color)
                .child(meta)
                .into_any_element()
        };

        h_flex()
            .px_4()
            .py_2()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(pal.line)
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(theme::fs(theme::FS_LG))
                    .text_color(pal.fg)
                    .child("生成工作台"),
            )
            .child(h_flex().min_w_0().items_center().child(meta_element))
            .child(div().flex_1())
            .when(self.draft.is_some(), |this| {
                this.child(
                    Button::new("workspace-toggle-framework")
                        .label(if self.framework_collapsed {
                            "展开框架"
                        } else {
                            "收起框架"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.framework_collapsed = !this.framework_collapsed;
                            cx.notify();
                        })),
                )
            })
            .when(self.busy(), |this| {
                this.child(
                    Button::new("workspace-stop")
                        .label("停止")
                        .on_click(cx.listener(|this, _, _, cx| this.stop(cx))),
                )
            })
            .when(!self.busy(), |this| {
                this.child(
                    Button::new("workspace-new")
                        .label("新建课程")
                        .on_click(cx.listener(|this, _, window, cx| this.new_course(window, cx))),
                )
            })
            .into_any_element()
    }

    /// 左栏：有框架就画布，没有就占位/入口提示。
    fn left_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.draft.is_some() {
            return self.render_framework_pane(window, cx);
        }
        let pal = theme::palette(cx.theme().is_dark());
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p_6()
            .gap_2()
            .text_color(pal.fg_dim)
            .text_size(theme::fs(theme::FS_SM))
            .child("框架会出现在这里")
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child("给个学习目标，agent 会先画一版草稿；也可以直接手搭或导入大纲。"),
            )
            .into_any_element()
    }

    /// 右栏：按阶段切换。
    fn right_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.phase {
            Phase::Intake => self.render_intake(window, cx),
            Phase::Grill => self.render_conversation(window, cx),
            Phase::Running => div()
                .id("workspace-right-pane")
                .relative()
                .size_full()
                .on_drag_move::<ProgressDrag>(cx.listener(
                    |this, event: &DragMoveEvent<ProgressDrag>, _, cx| {
                        let height = f32::from(event.bounds.size.height);
                        if height <= 0.0 {
                            return;
                        }
                        let bottom = f32::from(event.bounds.origin.y) + height;
                        let pointer = f32::from(event.event.position.y);
                        let ratio = (bottom - pointer - BAR_HEIGHT) / height;
                        this.set_progress_ratio(ratio, cx);
                    },
                ))
                .child(
                    v_flex()
                        .size_full()
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .child(self.render_conversation(window, cx)),
                        )
                        .child(
                            div()
                                .h(px(BAR_HEIGHT))
                                .flex_shrink_0()
                                .child(self.render_progress_bar(cx)),
                        ),
                )
                .when(self.progress_open, |this| {
                    this.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(BAR_HEIGHT))
                            .h(relative(self.progress_ratio))
                            .child(self.render_progress_drawer(cx)),
                    )
                })
                .into_any_element(),
            Phase::Review => self.render_review(window, cx),
        }
    }
}
