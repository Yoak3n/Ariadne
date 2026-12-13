//! quiz 块：详情面可点选 + 显示答案；实时面只读展示题干与选项。

use std::collections::HashMap;

use ariadne_pipeline::chat::blocks::{quiz_fingerprint, QuizMode, QuizSpec};
use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Render};
use gpui_kit::component::{h_flex, ActiveTheme as _};

use super::quiz_shared::{container, mode_badge};
use crate::theme;

/// 同一题的作答历史：最新一次选了什么 + 一共答了几次。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuizHistory {
    pub selected: Vec<usize>,
    pub attempts: usize,
}

/// 一轮里按（块序号, 题目指纹）索引的作答历史。
pub type QuizHistoryMap = HashMap<(usize, String), QuizHistory>;

/// 作答落库需要的轮上下文。
#[derive(Debug, Clone)]
pub struct QuizScope {
    pub domain_id: String,
    pub turn: u32,
}

/// 一个选项在界面上的状态（纯逻辑，单测覆盖）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionState {
    Neutral,
    Selected,
    Correct,
    Wrong,
}

/// 选项状态：显示答案后以「正确 / 选错」优先于选中态。
pub fn option_state(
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
pub enum Grade {
    Unanswered,
    Correct,
    Wrong,
}

pub fn grade(selected: &[usize], answer: &[usize]) -> Grade {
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

/// 详情面的 quiz 卡片：选中态、是否已显示答案、历史作答次数。
pub struct QuizCard {
    id: String,
    spec: QuizSpec,
    block_index: usize,
    fingerprint: String,
    scope: Option<QuizScope>,
    selected: Vec<usize>,
    revealed: bool,
    attempts: usize,
    /// 用户已经动过这张卡：历史晚到也不覆盖他的选择。
    touched: bool,
}

impl QuizCard {
    pub fn new(id: String, spec: QuizSpec, block_index: usize, scope: Option<QuizScope>) -> Self {
        let fingerprint = quiz_fingerprint(&spec);
        Self {
            id,
            spec,
            block_index,
            fingerprint,
            scope,
            selected: Vec::new(),
            revealed: false,
            attempts: 0,
            touched: false,
        }
    }

    /// 这张卡在作答历史里的键。
    pub fn key(&self) -> (usize, String) {
        (self.block_index, self.fingerprint.clone())
    }

    /// 当前已揭晓的作答（重建块列表时用来保留本地历史）。
    pub fn snapshot_history(&self) -> Option<QuizHistory> {
        (self.revealed && !self.selected.is_empty()).then(|| QuizHistory {
            selected: self.selected.clone(),
            attempts: self.attempts,
        })
    }

    /// 把落库的历史套回来；已经动过的卡不覆盖当前选择。
    pub fn set_history(&mut self, history: Option<QuizHistory>, cx: &mut Context<Self>) {
        let history_attempts = history.as_ref().map(|item| item.attempts).unwrap_or(0);
        if !self.touched {
            self.attempts = history_attempts;
            match history {
                Some(history) => {
                    self.selected = history.selected;
                    self.revealed = true;
                }
                None => {
                    self.selected.clear();
                    self.revealed = false;
                }
            }
        } else {
            self.attempts = self.attempts.max(history_attempts);
        }
        cx.notify();
    }

    /// 同一位置的 quiz 文本变了才重置作答状态（流式刷新不清选择）。
    pub fn sync(&mut self, spec: &QuizSpec, cx: &mut Context<Self>) {
        if &self.spec == spec {
            return;
        }
        self.spec = spec.clone();
        self.fingerprint = quiz_fingerprint(spec);
        self.selected.clear();
        self.revealed = false;
        self.attempts = 0;
        self.touched = false;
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
        self.touched = true;
        cx.notify();
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        if !self.revealed {
            self.revealed = true;
            self.touched = true;
            if !self.selected.is_empty() {
                self.attempts += 1;
                let correct = grade(&self.selected, &self.spec.answer) == Grade::Correct;
                if let Some(scope) = &self.scope {
                    let db_path = crate::store::state_db_path();
                    let domain_id = scope.domain_id.clone();
                    let turn = scope.turn;
                    let block_index = self.block_index;
                    let fingerprint = self.fingerprint.clone();
                    let selected = self.selected.clone();
                    cx.background_executor()
                        .spawn(async move {
                            crate::store::add_quiz_attempt(
                                &db_path,
                                &domain_id,
                                turn,
                                block_index,
                                &fingerprint,
                                &selected,
                                correct,
                            )
                            .ok()
                        })
                        .detach();
                }
            }
            cx.notify();
        }
    }

    /// 再做一次：保留历史次数，清掉本次选择。
    fn retry(&mut self, cx: &mut Context<Self>) {
        if !self.revealed {
            return;
        }
        self.selected.clear();
        self.revealed = false;
        self.touched = true;
        cx.notify();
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
                    )
                    .when(self.attempts > 1, |this| {
                        this.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(format!("已作答 {} 次", self.attempts)),
                        )
                    }),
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
            card = card.child(
                h_flex().pt_1().child(
                    div()
                        .id(format!("{}-retry", self.id))
                        .cursor_pointer()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.accent)
                        .child("重做")
                        .on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
                ),
            );
        }

        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> QuizSpec {
        QuizSpec {
            mode: QuizMode::Single,
            question: "选哪个？".into(),
            options: vec!["A".into(), "B".into()],
            answer: vec![2],
            explain: None,
        }
    }

    #[test]
    fn snapshot_history_only_after_reveal() {
        let mut card = QuizCard::new("q".into(), spec(), 0, None);
        assert_eq!(card.snapshot_history(), None);

        card.selected = vec![1];
        card.attempts = 2;
        assert_eq!(card.snapshot_history(), None, "没揭晓的草稿不算历史");

        card.revealed = true;
        assert_eq!(
            card.snapshot_history(),
            Some(QuizHistory {
                selected: vec![1],
                attempts: 2
            })
        );
    }

    #[test]
    fn key_combines_block_index_and_fingerprint() {
        let card = QuizCard::new("q".into(), spec(), 3, None);
        let (block, fingerprint) = card.key();
        assert_eq!(block, 3);
        assert_eq!(fingerprint, quiz_fingerprint(&spec()));
    }
}
