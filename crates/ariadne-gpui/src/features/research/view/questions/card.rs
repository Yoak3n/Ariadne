//! 生成线的提问表单：一张卡多题、一次提交、按题回填。
//!
//! 卡片状态与渲染都在这里；`ResearchView` 只持有 `question: Option<AskFormCard>`。

use std::collections::BTreeSet;

use ariadne_pipeline::research::{
    validate_answer, AskAnswer, AskForm, AskItemAnswer, AskQuestionKind,
};
use gpui::{AppContext, Context, Entity, Window};
use gpui_kit::component::input::InputState;

use crate::features::research::state::{ChatEntry, Phase};
use crate::features::research::ResearchView;
use crate::store;

/// 一张待答表单。
pub(crate) struct AskFormCard {
    pub form: AskForm,
    /// 每题选中了哪些选项（按选项原文）。
    pub selected: Vec<BTreeSet<String>>,
    /// 填空题的输入实体（渲染时懒创建）。
    pub text_inputs: Vec<Option<Entity<InputState>>>,
    /// 上次提交的校验错误。
    pub error: Option<String>,
}

impl AskFormCard {
    pub(crate) fn from_form(form: AskForm) -> Self {
        let count = form.questions.len();
        Self {
            form,
            selected: vec![BTreeSet::new(); count],
            text_inputs: vec![None; count],
            error: None,
        }
    }

    fn with_error(mut self, error: String) -> Self {
        self.error = Some(error);
        self
    }

    /// 读当前选择与填空，拼成整张答案。
    fn answer(&self, cx: &gpui::App) -> AskAnswer {
        let answers = self
            .form
            .questions
            .iter()
            .enumerate()
            .map(|(index, question)| {
                let values = match question.kind {
                    AskQuestionKind::Single => self.selected[index]
                        .iter()
                        .next()
                        .cloned()
                        .into_iter()
                        .collect(),
                    AskQuestionKind::Multiple => self.selected[index].iter().cloned().collect(),
                    AskQuestionKind::Text => Vec::new(),
                };
                let text = match question.kind {
                    AskQuestionKind::Text => self.text_inputs[index]
                        .as_ref()
                        .map(|input| input.read(cx).value().trim().to_string())
                        .filter(|text| !text.is_empty()),
                    _ => None,
                };
                AskItemAnswer {
                    id: question.id.clone(),
                    values,
                    text,
                    skipped: false,
                }
            })
            .collect();
        AskAnswer { answers }
    }
}

impl ResearchView {
    /// 渲染前把填空题的输入实体补齐（`render` 里有 Window）。
    pub(super) fn ensure_question_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.question.as_mut() else {
            return;
        };
        for (index, question) in card.form.questions.iter().enumerate() {
            if question.kind == AskQuestionKind::Text && card.text_inputs[index].is_none() {
                card.text_inputs[index] =
                    Some(cx.new(|cx| InputState::new(window, cx).placeholder("填写你的回答…")));
            }
        }
    }

    /// 勾选/取消一个选项（单选互斥，多选可多个）。
    pub(super) fn toggle_question_option(
        &mut self,
        question_index: usize,
        option: String,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.question.as_mut() else {
            return;
        };
        let Some(kind) = card
            .form
            .questions
            .get(question_index)
            .map(|question| question.kind)
        else {
            return;
        };
        let selected = &mut card.selected[question_index];
        match kind {
            AskQuestionKind::Single => {
                selected.clear();
                selected.insert(option);
            }
            AskQuestionKind::Multiple => {
                if !selected.remove(&option) {
                    selected.insert(option);
                }
            }
            AskQuestionKind::Text => return,
        }
        card.error = None;
        cx.notify();
    }

    /// 提交（或整张跳过）；校验不过就把卡片留在原地并显示原因。
    pub(super) fn submit_question_form(
        &mut self,
        skipped: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.question.take() else {
            return;
        };
        let answer = if skipped {
            AskAnswer::skipped(&card.form)
        } else {
            card.answer(cx)
        };
        if !skipped {
            if let Err(error) = validate_answer(&card.form, &answer) {
                self.question = Some(card.with_error(error));
                cx.notify();
                return;
            }
        }
        if let Some(pending) = &self.pending {
            pending.answer(&card.form.id, answer.clone());
        }
        let summary = answer_summary(&card.form, &answer);
        if self.grill_running || self.phase == Phase::Grill {
            if let Some(domain) = self.domain_key(cx) {
                let db_path = store::state_db_path();
                let persist = summary.clone();
                cx.background_executor()
                    .spawn(
                        async move { store::append_grill_answer(&db_path, &domain, &persist).ok() },
                    )
                    .detach();
            }
        }
        self.chat.push(if skipped {
            ChatEntry::system("已跳过这次提问。")
        } else {
            ChatEntry::user(summary)
        });
        cx.notify();
    }
}

/// 给用户看/落 grill.md 的表单摘要（题目 + 选项）。
pub(crate) fn question_summary(form: &AskForm) -> String {
    let mut lines = Vec::new();
    if let Some(title) = &form.title {
        lines.push(title.clone());
    }
    for (index, question) in form.questions.iter().enumerate() {
        let mut line = format!("{}. {}", index + 1, question.prompt);
        if !question.options.is_empty() {
            line.push_str(&format!("（选项：{}）", question.options.join(" / ")));
        }
        if question.required {
            line.push_str("（必答）");
        }
        lines.push(line);
    }
    lines.join("\n")
}

/// 给用户看/落 grill.md 的一段答案摘要。
pub(crate) fn answer_summary(form: &AskForm, answer: &AskAnswer) -> String {
    let mut lines = Vec::new();
    for (index, question) in form.questions.iter().enumerate() {
        let item = answer.answers.iter().find(|item| item.id == question.id);
        let shown = match item {
            Some(item) if !item.skipped => match question.kind {
                AskQuestionKind::Text => item.text.clone().unwrap_or_default(),
                AskQuestionKind::Single | AskQuestionKind::Multiple => item.values.join("、"),
            },
            _ => "（跳过）".to_string(),
        };
        let shown = if shown.trim().is_empty() {
            "（跳过）".to_string()
        } else {
            shown
        };
        lines.push(format!("{}. {}：{}", index + 1, question.prompt, shown));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_pipeline::research::{AskQuestion, AskQuestionKind};

    fn form() -> AskForm {
        AskForm {
            id: "c1".into(),
            title: None,
            questions: vec![
                AskQuestion {
                    id: "q1".into(),
                    kind: AskQuestionKind::Single,
                    prompt: "起点？".into(),
                    options: vec!["零基础".into(), "会别的语言".into()],
                    required: true,
                },
                AskQuestion {
                    id: "q2".into(),
                    kind: AskQuestionKind::Text,
                    prompt: "想先弄清什么？".into(),
                    options: Vec::new(),
                    required: false,
                },
            ],
        }
    }

    #[test]
    fn summary_lists_each_answer_and_skips() {
        let answer = AskAnswer {
            answers: vec![
                AskItemAnswer {
                    id: "q1".into(),
                    values: vec!["零基础".into()],
                    text: None,
                    skipped: false,
                },
                AskItemAnswer {
                    id: "q2".into(),
                    values: Vec::new(),
                    text: None,
                    skipped: true,
                },
            ],
        };
        let text = answer_summary(&form(), &answer);
        assert!(text.contains("1. 起点？：零基础"), "{text}");
        assert!(text.contains("2. 想先弄清什么？：（跳过）"), "{text}");
    }
}
