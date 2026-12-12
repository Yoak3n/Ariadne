//! 提问表单的答案 → 给模型看的一小段人话。
//!
//! 模型拿到的是「哪一题、用户选了什么」，不是 JSON；跳过逐题标出来，
//! 否则模型会把「跳过」当成「没问过」再问一遍。

use super::contract::{AskAnswer, AskForm, AskQuestionKind};

/// 渲染整张表单的答案。
pub(super) fn render_answer(form: &AskForm, answer: &AskAnswer) -> String {
    if answer.all_skipped() {
        return "用户跳过了这次提问。按最合理假设继续，并在结果里标明这个假设。".to_string();
    }
    let mut lines = vec!["用户这样回答：".to_string()];
    let mut skipped = 0usize;
    for question in &form.questions {
        let shown = answer
            .answers
            .iter()
            .find(|item| item.id == question.id)
            .and_then(|item| shown_of(question, item));
        match shown {
            Some(text) if !text.is_empty() => {
                lines.push(format!("- {}：{}", question.prompt.trim(), text));
            }
            _ => {
                skipped += 1;
                lines.push(format!("- {}：（跳过）", question.prompt.trim()));
            }
        }
    }
    if skipped > 0 {
        lines.push(format!(
            "（其中 {skipped} 题用户跳过；按最合理假设继续，并在结果里标明假设。）"
        ));
    }
    lines.join("\n")
}

fn shown_of(
    question: &super::contract::AskQuestion,
    item: &super::contract::AskItemAnswer,
) -> Option<String> {
    if item.skipped {
        return None;
    }
    match question.kind {
        AskQuestionKind::Text => item
            .text
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string),
        AskQuestionKind::Single | AskQuestionKind::Multiple => {
            let values: Vec<&str> = item
                .values
                .iter()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .collect();
            (!values.is_empty()).then(|| values.join("、"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ask::contract::{AskItemAnswer, AskQuestion, AskQuestionKind};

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
                    kind: AskQuestionKind::Multiple,
                    prompt: "想学哪些？".into(),
                    options: vec!["语法".into(), "项目".into()],
                    required: false,
                },
                AskQuestion {
                    id: "q3".into(),
                    kind: AskQuestionKind::Text,
                    prompt: "还想问什么？".into(),
                    options: Vec::new(),
                    required: false,
                },
            ],
        }
    }

    fn item(id: &str, values: &[&str], text: Option<&str>, skipped: bool) -> AskItemAnswer {
        AskItemAnswer {
            id: id.into(),
            values: values.iter().map(|v| v.to_string()).collect(),
            text: text.map(str::to_string),
            skipped,
        }
    }

    #[test]
    fn renders_each_question_with_its_answer() {
        let answer = AskAnswer {
            answers: vec![
                item("q1", &["零基础"], None, false),
                item("q2", &["语法", "项目"], None, false),
                item("q3", &[], Some("先讲环境"), false),
            ],
        };
        let text = render_answer(&form(), &answer);
        assert!(text.contains("起点？：零基础"), "{text}");
        assert!(text.contains("想学哪些？：语法、项目"), "{text}");
        assert!(text.contains("还想问什么？：先讲环境"), "{text}");
    }

    #[test]
    fn skipped_items_are_marked_and_counted() {
        let answer = AskAnswer {
            answers: vec![
                item("q1", &["零基础"], None, false),
                item("q2", &[], None, true),
            ],
        };
        let text = render_answer(&form(), &answer);
        assert!(text.contains("（跳过）"), "{text}");
        assert!(text.contains("其中 2 题"), "{text}");
    }

    #[test]
    fn all_skipped_returns_the_assumption_line() {
        let answer = AskAnswer::skipped(&form());
        let text = render_answer(&form(), &answer);
        assert!(text.contains("跳过"), "{text}");
        assert!(text.contains("假设"), "{text}");
    }
}
