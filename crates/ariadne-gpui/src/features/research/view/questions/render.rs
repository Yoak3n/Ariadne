//! 多题表单的渲染（从 `questions` 拆出）。

use ariadne_pipeline::research::AskQuestionKind;
use gpui::prelude::*;
use gpui::{div, px, AnyElement, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};

use crate::features::research::ResearchView;
use crate::theme;

impl ResearchView {
    /// 一张多题卡。
    pub(crate) fn render_question_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.ensure_question_inputs(window, cx);
        let pal = theme::palette(cx.theme().is_dark());
        let Some(card) = self.question.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let mut body = v_flex()
            .id("ask-form")
            .gap_2()
            .p_3()
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(pal.line)
            .bg(pal.bg_soft)
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(
                        card.form
                            .title
                            .clone()
                            .unwrap_or_else(|| "需要你确认".into()),
                    ),
            );
        for (index, question) in card.form.questions.iter().enumerate() {
            let required = if question.required { " · 必答" } else { "" };
            body =
                body.child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::fs(theme::FS_SM))
                                .text_color(pal.fg)
                                .child(format!("{}. {}{required}", index + 1, question.prompt)),
                        )
                        .when(question.kind != AskQuestionKind::Text, |d| {
                            d.child(h_flex().gap_1().flex_wrap().children(
                                question.options.iter().enumerate().map(
                                    |(option_index, option)| {
                                        let selected = card.selected[index].contains(option);
                                        let option_value = option.clone();
                                        div()
                                            .id(gpui::ElementId::Name(
                                                format!("ask-{index}-{option_index}").into(),
                                            ))
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(theme::RADIUS_SM))
                                            .border_1()
                                            .border_color(if selected {
                                                pal.accent
                                            } else {
                                                pal.line
                                            })
                                            .bg(if selected { pal.accent } else { pal.bg })
                                            .text_color(if selected { pal.bg } else { pal.fg_dim })
                                            .text_size(theme::fs(theme::FS_XS))
                                            .cursor_pointer()
                                            .child(option.clone())
                                            .on_click(cx.listener(
                                                move |this, _: &gpui::ClickEvent, _, cx| {
                                                    this.toggle_question_option(
                                                        index,
                                                        option_value.clone(),
                                                        cx,
                                                    );
                                                },
                                            ))
                                            .into_any_element()
                                    },
                                ),
                            ))
                        })
                        .when(question.kind == AskQuestionKind::Text, |d| {
                            d.child(match card.text_inputs[index].as_ref() {
                                Some(input) => Input::new(input).w_full().into_any_element(),
                                None => div().into_any_element(),
                            })
                        }),
                );
        }
        if let Some(error) = &card.error {
            body = body.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.error)
                    .child(error.clone()),
            );
        }
        body = body.child(
            h_flex()
                .gap_2()
                .justify_end()
                .child(
                    Button::new("ask-submit")
                        .label("提交")
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                            this.submit_question_form(false, window, cx);
                        })),
                )
                .child(Button::new("ask-skip").label("跳过").on_click(cx.listener(
                    |this, _: &gpui::ClickEvent, window, cx| {
                        this.submit_question_form(true, window, cx);
                    },
                ))),
        );
        body.into_any_element()
    }
}
