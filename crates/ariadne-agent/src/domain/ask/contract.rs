//! 提问卡的契约与词表（工具层只校验形状）。
//!
//! 一张卡是**一张表单**：一次可问多题，用户一次提交，答案按题回填。
//! 旧版「一题一卡」的往返把用户拆成几次输入，这里一次问完。

use serde::{Deserialize, Serialize};

/// 一张表单最多几题。
pub const MAX_ASK_QUESTIONS: usize = 6;
/// 单选/多选最多几个选项。
pub const MAX_ASK_OPTIONS: usize = 8;
/// 单个选项最长字数。
pub const MAX_OPTION_CHARS: usize = 60;
/// 问题最长字数。
pub const MAX_QUESTION_CHARS: usize = 500;
/// 填空题答案最长字数。
pub const MAX_ANSWER_TEXT_CHARS: usize = 2_000;

/// 一道题的作答形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskQuestionKind {
    /// 单选：选项里挑一个。
    Single,
    /// 多选：选项里挑任意多个。
    Multiple,
    /// 填空：自由文本。
    Text,
}

/// 表单里的一道题。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskQuestion {
    /// 题号（UI 回填答案时认它；模型没给时工具层补 `q1..`）。
    pub id: String,
    /// 作答形态。
    #[serde(rename = "type")]
    pub kind: AskQuestionKind,
    /// 问题正文。
    pub prompt: String,
    /// 选项（单选/多选必给；填空题留空）。
    #[serde(default)]
    pub options: Vec<String>,
    /// 是否必答（默认 true；整张表单仍可跳过）。
    #[serde(default = "default_true")]
    pub required: bool,
}

fn default_true() -> bool {
    true
}

/// 一张提问表单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskForm {
    /// 表单 id（工具层用 `ToolRun.call_id`；UI 回答案时带上）。
    pub id: String,
    /// 表单标题（可选，给用户看的一句话）。
    #[serde(default)]
    pub title: Option<String>,
    /// 题目，顺序即展示顺序。
    pub questions: Vec<AskQuestion>,
}

/// 一道题的答案。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskItemAnswer {
    /// 对应 [`AskQuestion::id`]。
    pub id: String,
    /// 单选/多选的选项原文（多选按选择顺序）。
    #[serde(default)]
    pub values: Vec<String>,
    /// 填空题的答案正文。
    #[serde(default)]
    pub text: Option<String>,
    /// 用户跳过了这道题。
    #[serde(default)]
    pub skipped: bool,
}

/// 用户的整张表单回答。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskAnswer {
    /// 按题顺序回填；id 与表单对应。
    #[serde(default)]
    pub answers: Vec<AskItemAnswer>,
}

impl AskAnswer {
    /// 整张跳过：每题都标 skipped。
    pub fn skipped(form: &AskForm) -> Self {
        Self {
            answers: form
                .questions
                .iter()
                .map(|q| AskItemAnswer {
                    id: q.id.clone(),
                    values: Vec::new(),
                    text: None,
                    skipped: true,
                })
                .collect(),
        }
    }

    /// 是否整张都跳过了。
    pub fn all_skipped(&self) -> bool {
        !self.answers.is_empty() && self.answers.iter().all(|a| a.skipped)
    }
}

/// 校验表单：题量、题号唯一、题干长度、题型与选项。
pub fn validate_form(form: &AskForm) -> Result<(), String> {
    if form.questions.is_empty() {
        return Err("至少要有一道题".to_string());
    }
    if form.questions.len() > MAX_ASK_QUESTIONS {
        return Err(format!("一次最多问 {MAX_ASK_QUESTIONS} 道题"));
    }
    if let Some(title) = &form.title {
        if title.chars().count() > MAX_QUESTION_CHARS {
            return Err(format!("表单标题太长（最多 {MAX_QUESTION_CHARS} 字）"));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (index, question) in form.questions.iter().enumerate() {
        let no = index + 1;
        if question.id.trim().is_empty() {
            return Err(format!("第 {no} 题缺 id"));
        }
        if !seen.insert(question.id.trim()) {
            return Err(format!("题号重复：{}", question.id));
        }
        validate_question(question).map_err(|e| format!("第 {no} 题：{e}"))?;
    }
    Ok(())
}

/// 校验一道题：题干、选项数量与长度、题型与选项的匹配。
pub fn validate_question(question: &AskQuestion) -> Result<(), String> {
    let text = question.prompt.trim();
    if text.is_empty() {
        return Err("题干不能为空".to_string());
    }
    if text.chars().count() > MAX_QUESTION_CHARS {
        return Err(format!("题干太长（最多 {MAX_QUESTION_CHARS} 字）"));
    }
    match question.kind {
        AskQuestionKind::Text => {
            if !question.options.is_empty() {
                return Err("填空题不该带选项".to_string());
            }
        }
        AskQuestionKind::Single | AskQuestionKind::Multiple => {
            if question.options.len() < 2 {
                return Err("单选/多选至少给 2 个选项".to_string());
            }
            if question.options.len() > MAX_ASK_OPTIONS {
                return Err(format!("选项最多 {MAX_ASK_OPTIONS} 个"));
            }
            let mut seen = std::collections::HashSet::new();
            for option in &question.options {
                let option = option.trim();
                if option.is_empty() {
                    return Err("选项不能为空".to_string());
                }
                if option.chars().count() > MAX_OPTION_CHARS {
                    return Err(format!("选项太长（最多 {MAX_OPTION_CHARS} 字）：{option}"));
                }
                if !seen.insert(option) {
                    return Err(format!("选项重复：{option}"));
                }
            }
        }
    }
    Ok(())
}

/// 校验一张答案：题号与表单一致，选项在表单里，必答题没被空着。
///
/// 宿主自己构造答案（gpui），这里兜的是「界面拼错了」而不是模型输入。
pub fn validate_answer(form: &AskForm, answer: &AskAnswer) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for item in &answer.answers {
        if !seen.insert(item.id.trim()) {
            return Err(format!("答案重复：{}", item.id));
        }
    }
    for question in &form.questions {
        let Some(item) = answer.answers.iter().find(|a| a.id == question.id) else {
            return Err(format!("缺第 {} 题的答案", question.id));
        };
        if item.skipped {
            continue;
        }
        let empty = item.values.iter().all(|v| v.trim().is_empty())
            && item.text.as_deref().map(str::trim).unwrap_or("").is_empty();
        if question.required && empty {
            return Err(format!("第 {} 题必答", question.id));
        }
        match question.kind {
            AskQuestionKind::Text => {
                if !item.values.is_empty() {
                    return Err(format!("第 {} 题是填空，不该有选项答案", question.id));
                }
                if let Some(text) = &item.text {
                    if text.chars().count() > MAX_ANSWER_TEXT_CHARS {
                        return Err(format!(
                            "第 {} 题答案太长（最多 {MAX_ANSWER_TEXT_CHARS} 字）",
                            question.id
                        ));
                    }
                }
            }
            AskQuestionKind::Single => {
                if item.values.len() > 1 {
                    return Err(format!("第 {} 题是单选，只能选一个", question.id));
                }
                if let Some(value) = item.values.first() {
                    if !question.options.iter().any(|o| o == value) {
                        return Err(format!("第 {} 题的答案不在选项里：{value}", question.id));
                    }
                }
            }
            AskQuestionKind::Multiple => {
                let mut picked = std::collections::HashSet::new();
                for value in &item.values {
                    if !question.options.iter().any(|o| o == value) {
                        return Err(format!("第 {} 题的答案不在选项里：{value}", question.id));
                    }
                    if !picked.insert(value) {
                        return Err(format!("第 {} 题重复选了：{value}", question.id));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(id: &str) -> AskQuestion {
        AskQuestion {
            id: id.into(),
            kind: AskQuestionKind::Single,
            prompt: "你的起点是？".into(),
            options: vec!["零基础".into(), "会别的语言".into()],
            required: true,
        }
    }

    fn form() -> AskForm {
        AskForm {
            id: "c1".into(),
            title: Some("开讲前".into()),
            questions: vec![
                single("q1"),
                AskQuestion {
                    id: "q2".into(),
                    kind: AskQuestionKind::Text,
                    prompt: "特别想先弄清什么？".into(),
                    options: Vec::new(),
                    required: false,
                },
            ],
        }
    }

    fn answer() -> AskAnswer {
        AskAnswer {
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
                    text: Some("先讲环境".into()),
                    skipped: false,
                },
            ],
        }
    }

    #[test]
    fn valid_form_and_answer_pass() {
        assert!(validate_form(&form()).is_ok());
        assert!(validate_answer(&form(), &answer()).is_ok());
    }

    #[test]
    fn duplicate_question_ids_are_rejected() {
        let mut f = form();
        f.questions[1].id = "q1".into();
        assert!(validate_form(&f).is_err());
    }

    #[test]
    fn text_question_must_not_carry_options() {
        let mut f = form();
        f.questions[1].options = vec!["a".into(), "b".into()];
        assert!(validate_form(&f).is_err());
    }

    #[test]
    fn single_question_needs_two_options() {
        let mut f = form();
        f.questions[0].options = vec!["只有一个".into()];
        assert!(validate_form(&f).is_err());
    }

    #[test]
    fn duplicate_options_are_rejected() {
        let mut f = form();
        f.questions[0].options = vec!["甲".into(), "甲".into()];
        assert!(validate_form(&f).is_err());
    }

    #[test]
    fn too_many_questions_are_rejected() {
        let mut f = form();
        f.questions = (0..=MAX_ASK_QUESTIONS)
            .map(|i| single(&format!("q{i}")))
            .collect();
        assert!(validate_form(&f).is_err());
    }

    #[test]
    fn answer_must_cover_every_question() {
        let mut a = answer();
        a.answers.pop();
        assert!(validate_answer(&form(), &a).is_err());
    }

    #[test]
    fn required_question_must_not_be_empty() {
        let mut a = answer();
        a.answers[0].values.clear();
        assert!(validate_answer(&form(), &a).is_err());
    }

    #[test]
    fn unknown_option_is_rejected() {
        let mut a = answer();
        a.answers[0].values = vec!["没这个".into()];
        assert!(validate_answer(&form(), &a).is_err());
    }

    #[test]
    fn skipped_answer_is_allowed_even_for_required() {
        let a = AskAnswer::skipped(&form());
        assert!(a.all_skipped());
        assert!(validate_answer(&form(), &a).is_ok());
    }
}
