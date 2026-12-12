//! quiz 块校验：题干 / 选项 / 答案 / 解释。

use super::types::{QuizMode, QuizSpec};
use super::validate::ValidBlock;

const MAX_QUESTION_CHARS: usize = 500;
const MIN_OPTIONS: usize = 2;
const MAX_OPTIONS: usize = 6;
const MAX_EXPLAIN_BYTES: usize = 2 * 1024;

pub(super) fn quiz(attr: Option<&str>, body: &str) -> Result<ValidBlock, String> {
    let mode = QuizMode::parse(attr)
        .ok_or_else(|| format!("quiz 模式「{}」不认识", attr.unwrap_or("")))?;
    let fields = quiz_fields(body)?;

    if fields.question.is_empty() {
        return Err("quiz 缺 question".into());
    }
    if fields.question.chars().count() > MAX_QUESTION_CHARS {
        return Err(format!("quiz 题干超过 {MAX_QUESTION_CHARS} 字"));
    }
    if !(MIN_OPTIONS..=MAX_OPTIONS).contains(&fields.options.len()) {
        return Err(format!(
            "quiz 选项应为 {MIN_OPTIONS}–{MAX_OPTIONS} 个，实际 {}",
            fields.options.len()
        ));
    }
    let explain = fields.explain.filter(|text| !text.is_empty());
    if let Some(explain) = &explain {
        if explain.len() > MAX_EXPLAIN_BYTES {
            return Err(format!("quiz 解释超过 {} KB", MAX_EXPLAIN_BYTES / 1024));
        }
    }
    let answer = parse_answers(&fields.answer, fields.options.len())?;
    if mode == QuizMode::Single && answer.len() != 1 {
        return Err("quiz single 只能有一个答案".into());
    }

    Ok(ValidBlock::Quiz(QuizSpec {
        mode,
        question: fields.question,
        options: fields.options,
        answer,
        explain,
    }))
}

struct QuizFields {
    question: String,
    options: Vec<String>,
    answer: String,
    explain: Option<String>,
}

/// `question:` / `options:` / `answer:` / `explain:` 的行式字段。
///
/// question 与 explain 支持续行；选项是 `options:` 之后的 `- ` 行。
fn quiz_fields(body: &str) -> Result<QuizFields, String> {
    let mut question = String::new();
    let mut options = Vec::new();
    let mut answer = String::new();
    let mut explain = String::new();
    let mut field = "";

    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if field == "options" && line.starts_with('-') {
            let option = line.trim_start_matches('-').trim();
            if option.is_empty() {
                return Err("quiz 有空选项".into());
            }
            options.push(option.to_string());
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "question" => {
                    field = "question";
                    append(&mut question, value);
                }
                "options" => {
                    if !value.is_empty() {
                        return Err("quiz 的 options 要单独一行".into());
                    }
                    field = "options";
                }
                "answer" => {
                    field = "answer";
                    answer = value.to_string();
                }
                "explain" => {
                    field = "explain";
                    append(&mut explain, value);
                }
                _ => return Err(format!("quiz 未知字段「{key}」")),
            }
            continue;
        }
        match field {
            "question" => append(&mut question, line),
            "explain" => append(&mut explain, line),
            _ => return Err(format!("quiz 无法解析的行：{line}")),
        }
    }

    Ok(QuizFields {
        question,
        options,
        answer,
        explain: (!explain.is_empty()).then_some(explain),
    })
}

/// 答案序号：1 起、逗号分隔、不重复、不越界。
fn parse_answers(input: &str, options: usize) -> Result<Vec<usize>, String> {
    if input.trim().is_empty() {
        return Err("quiz 缺 answer".into());
    }
    let mut answers = Vec::new();
    for part in input.split(',') {
        let number: usize = part
            .trim()
            .parse()
            .map_err(|_| format!("quiz answer「{}」不是序号", part.trim()))?;
        if number == 0 {
            return Err("quiz answer 从 1 起".into());
        }
        if number > options {
            return Err(format!("quiz answer {number} 超出选项数 {options}"));
        }
        if answers.contains(&number) {
            return Err(format!("quiz answer {number} 重复"));
        }
        answers.push(number);
    }
    if answers.is_empty() {
        return Err("quiz 缺 answer".into());
    }
    Ok(answers)
}

/// 追加一行（非空时换行分隔）。
fn append(target: &mut String, line: &str) {
    if line.is_empty() {
        return;
    }
    if !target.is_empty() {
        target.push('\n');
    }
    target.push_str(line);
}
