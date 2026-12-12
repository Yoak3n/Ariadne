//! 入口页：学习目标 / 我有框架（粘贴、导入、手搭）。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, ClickEvent, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::ResearchView;
use crate::features::research::state::IntakeMode;
use crate::theme;

impl ResearchView {
    pub(super) fn render_intake(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs = h_flex()
            .gap_2()
            .px_4()
            .pt_3()
            .child(self.mode_tab(IntakeMode::Goal, "学习目标", cx))
            .child(self.mode_tab(IntakeMode::Framework, "我有框架", cx));

        let body: AnyElement = match self.mode {
            IntakeMode::Goal => self.goal_form(cx),
            IntakeMode::Framework => self.framework_form(cx),
        };

        v_flex()
            .size_full()
            .child(tabs)
            .child(
                div()
                    .id("workspace-intake-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.page_scroll)
                    .child(
                        v_flex()
                            .px_4()
                            .py_3()
                            .gap_3()
                            .child(body)
                            .child(self.reference_controls(cx)),
                    ),
            )
            .into_any_element()
    }

    fn mode_tab(
        &self,
        mode: IntakeMode,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let active = self.mode == mode;
        div()
            .id(gpui::ElementId::Name(format!("intake-mode-{label}").into()))
            .px_3()
            .py_1()
            .rounded(px(theme::RADIUS_SM))
            .text_size(theme::fs(theme::FS_SM))
            .cursor_pointer()
            .when(active, |d| d.bg(pal.accent).text_color(pal.bg))
            .when(!active, |d| d.bg(pal.bg_soft).text_color(pal.fg_dim))
            .child(label)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.mode = mode;
                this.draft_error = None;
                cx.notify();
            }))
            .into_any_element()
    }

    fn goal_form(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg_dim)
                    .child("一句话说清想学什么；agent 会先画一版框架，再问几个关键问题。"),
            )
            .child(Input::new(&self.goal))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("workspace-grill")
                            .label("先聊聊")
                            .on_click(cx.listener(|this, _, _, cx| this.start_grill(cx))),
                    )
                    .child(
                        Button::new("workspace-generate")
                            .label("直接生成")
                            .on_click(cx.listener(|this, _, _, cx| this.begin_generate(cx))),
                    ),
            )
            .into_any_element()
    }

    fn framework_form(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let has_draft = self.draft.is_some();
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg_dim)
                    .child("粘一份大纲（Markdown 标题 / 缩进列表），或导入 OPML / FreeMind / XMind；也可以从空白开始手搭。"),
            )
            .child(Input::new(&self.title))
            .child(Textarea::new(&self.outline).min_h(px(120.0)))
            .when_some(self.draft_error.clone(), |this, error| {
                this.child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.error)
                        .child(error),
                )
            })
            .child(
                h_flex().gap_2().flex_wrap().child(
                    Button::new("workspace-parse")
                        .label("解析大纲")
                        .on_click(cx.listener(|this, _, _, cx| this.parse_outline_now(cx))),
                )
                .child(
                    Button::new("workspace-import")
                        .label("导入文件")
                        .on_click(cx.listener(|this, _, _, cx| this.import_outline(cx))),
                )
                .child(
                    Button::new("workspace-manual")
                        .label("手工搭")
                        .on_click(cx.listener(|this, _, _, cx| this.manual_framework(cx))),
                )
                .when(has_draft, |this| {
                    this.child(
                        Button::new("workspace-fill")
                            .label("开始补齐")
                            .on_click(cx.listener(|this, _, _, cx| this.begin_generate(cx))),
                    )
                }),
            )
            .into_any_element()
    }
}
