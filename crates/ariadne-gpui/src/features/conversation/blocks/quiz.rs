//! quiz 块：详情面可点选 + 显示答案；实时面只读展示题干与选项。

use ariadne_pipeline::chat::blocks::{QuizMode, QuizSpec};
use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Render};
use gpui_kit::component::{h_flex, ActiveTheme as _};

use super::quiz_shared::{container, mode_badge};
use crate::theme;

/// 一个选项在界面上的状态（纯逻辑，单测覆盖）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OptionState {
    Neutral,
    Selected,
    Correct,
    Wrong,
}

/// 选项状态：显示答案后以「正确 / 选错」优先于选中态。
pub(crate) fn option_state(
    option: usize,
    selected: &[usize],
    answer: &[usize],
    revealed: bool,
) -> OptionState {
    if revealed {
        if answer.contains(&option) {
            return OptionState::Correct;
        }
        if selected.contains(&option) {
            return OptionState::Wrong;
        }
        return OptionState::Neutral;
    }
    if selected.contains(&option) {
        OptionState::Selected
    } else {
        OptionState::Neutral
    }
}

/// 作答结果（只用于文案与颜色，不落库）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grade {
    Unanswered,
    Correct,
    Wrong,
}

pub(crate) fn grade(selected: &[usize], answer: &[usize]) -> Grade {
    if selected.is_empty() {
        return Grade::Unanswered;
    }
    let same = selected.len() == answer.len() && answer.iter().all(|item| selected.contains(item));
    if same {
        Grade::Correct
    } else {
        Grade::Wrong
    }
}

/// 详情面的 quiz 卡片：选中态与「是否已显示答案」。
pub(crate) struct QuizCard {
    id: String,
    spec: QuizSpec,
    selected: Vec<usize>,
    revealed: bool,
}

impl QuizCard {
    pub(crate) fn new(id: String, spec: QuizSpec) -> Self {
        Self {
            id,
            spec,
            selected: Vec::new(),
            revealed: false,
        }
    }

    /// 同一位置的 quiz 文本变了才重置作答状态（流式刷新不清选择）。
    pub(crate) fn sync(&mut self, spec: &QuizSpec, cx: &mut Context<Self>) {
        if &self.spec == spec {
            return;
        }
        self.spec = spec.clone();
        self.selected.clear();
        self.revealed = false;
        cx.notify();
    }

    fn toggle(&mut self, option: usize, cx: &mut Context<Self>) {
        if self.revealed {
            return;
        }
        if self.spec.mode == QuizMode::Single {
            self.selected = vec![option];
        } else if let Some(position) = self.selected.iter().position(|item| *item == option) {
            self.selected.remove(position);
        } else {
            self.selected.push(option);
        }
        self.selected.sort_unstable();
        cx.notify();
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        if !self.revealed {
            self.revealed = true;
            cx.notify();
        }
    }
}

impl Render for QuizCard {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let mut card = container(&pal).child(
            h_flex()
                .items_start()
                .gap_2()
                .child(mode_badge(self.spec.mode, &pal))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_BASE))
                        .child(self.spec.question.clone()),
                ),
        );

        for (index, option) in self.spec.options.iter().enumerate() {
            let number = index + 1;
            let state = option_state(number, &self.selected, &self.spec.answer, self.revealed);
            let (border, marker, tag) = match state {
                OptionState::Neutral => (pal.line, pal.fg_faint, None),
                OptionState::Selected => (pal.accent, pal.accent, None),
                OptionState::Correct => (pal.ok, pal.ok, Some(("正确", pal.ok))),
                OptionState::Wrong => (pal.error, pal.error, Some(("你选的", pal.error))),
            };
            let selected = self.selected.contains(&number);
            let mut row = h_flex()
                .id(format!("{}-option-{number}", self.id))
                .w_full()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(px(theme::RADIUS_SM))
                .border_1()
                .border_color(border)
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(marker)
                        .child(if selected { "●" } else { "○" }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .child(format!("{number}. {option}")),
                );
            if let Some((label, color)) = tag {
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(color)
                        .child(label),
                );
            }
            if !self.revealed {
                row = row
                    .cursor_pointer()
                    .hover(|row| row.bg(pal.bg_hover))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle(number, cx)),
                    );
            }
            card = card.child(row);
        }

        if !self.revealed {
            card = card.child(
                h_flex().items_center().pt_1().child(
                    div()
                        .id(format!("{}-reveal", self.id))
                        .cursor_pointer()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.accent)
                        .child("显示答案")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reveal(cx))),
                ),
            );
        } else {
            let answers = self
                .spec
                .answer
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let (label, color) = match grade(&self.selected, &self.spec.answer) {
                Grade::Unanswered => ("未作答", pal.fg_dim),
                Grade::Correct => ("答对了", pal.ok),
                Grade::Wrong => ("答错了", pal.error),
            };
            card = card.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(format!("答案：{answers}")),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(color)
                            .child(label),
                    ),
            );
            if let Some(explain) = &self.spec.explain {
                card = card.child(
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.fg_dim)
                        .line_height(gpui::relative(theme::LH_BASE))
                        .child(explain.clone()),
                );
            }
        }

        card
    }
}
