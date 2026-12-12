//! `ask_user` 参数 → 表单：容错解析 + 题号归一。
//!
//! 模型写的形状不会永远标准（旧版单题字段、题型别名都出现过），这里认得出就认；
//! 认不出时把「第几题、哪个字段、该写成什么」说清楚，而不是回一句「格式不对」。

use serde_json::Value;

use super::contract::{validate_form, AskForm, AskQuestion, AskQuestionKind};

/// 把工具参数解析成表单；`call_id` 是表单 id（工具层用）。
pub(super) fn parse_form(call_id: &str, arguments: &Value) -> Result<AskForm, String> {
    let questions = arguments
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            "questions 必给，是一组题：{ questions: [{ type: \"single\"|\"multiple\"|\"text\", prompt, options?, required? }] }"
                .to_string()
        })?;
    let mut parsed = Vec::with_capacity(questions.len());
    for (index, raw) in questions.iter().enumerate() {
        parsed.push(parse_question(index, raw)?);
    }
    let form = AskForm {
        id: call_id.to_string(),
        title: arguments
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        questions: parsed,
    };
    validate_form(&form).map_err(|e| format!("提问表单不合法：{e}"))?;
    Ok(form)
}

fn parse_question(index: usize, raw: &Value) -> Result<AskQuestion, String> {
    let no = index + 1;
    let object = raw
        .as_object()
        .ok_or_else(|| format!("第 {no} 题要是一个对象"))?;
    let kind_raw = object
        .get("type")
        .or_else(|| object.get("kind"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("第 {no} 题缺 type（single / multiple / text）"))?;
    let kind = parse_kind(kind_raw).ok_or_else(|| {
        format!("第 {no} 题的 type「{kind_raw}」认不出：只认 single / multiple / text")
    })?;
    let prompt = object
        .get("prompt")
        .or_else(|| object.get("question"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("第 {no} 题缺 prompt"))?
        .trim()
        .to_string();
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("q{no}"));
    let options = match object.get("options") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::trim)
                    .map(str::to_string)
                    .ok_or_else(|| format!("第 {no} 题的 options 每一项都要是字符串"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err(format!("第 {no} 题的 options 要是一个字符串数组")),
    };
    let required = object
        .get("required")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Ok(AskQuestion {
        id,
        kind,
        prompt,
        options,
        required,
    })
}

fn parse_kind(raw: &str) -> Option<AskQuestionKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "single" | "radio" | "choice" => Some(AskQuestionKind::Single),
        "multiple" | "multi" | "checkbox" => Some(AskQuestionKind::Multiple),
        "text" | "input" | "short" => Some(AskQuestionKind::Text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_multi_question_form_and_fills_ids() {
        let form = parse_form(
            "c1",
            &serde_json::json!({
                "title": "开讲前",
                "questions": [
                    {"type": "single", "prompt": "起点？", "options": ["零基础", "会别的语言"]},
                    {"type": "text", "prompt": "想先弄清什么？", "required": false}
                ]
            }),
        )
        .unwrap();
        assert_eq!(form.id, "c1");
        assert_eq!(form.title.as_deref(), Some("开讲前"));
        assert_eq!(form.questions[0].id, "q1");
        assert_eq!(form.questions[1].id, "q2");
        assert_eq!(form.questions[0].kind, AskQuestionKind::Single);
        assert_eq!(form.questions[1].kind, AskQuestionKind::Text);
        assert!(!form.questions[1].required);
    }

    #[test]
    fn accepts_type_aliases_and_old_prompt_field() {
        let form = parse_form(
            "c2",
            &serde_json::json!({
                "questions": [
                    {"type": "radio", "question": "起点？", "options": ["甲", "乙"]},
                    {"kind": "checkbox", "prompt": "想要哪些？", "options": ["A", "B"]}
                ]
            }),
        )
        .unwrap();
        assert_eq!(form.questions[0].kind, AskQuestionKind::Single);
        assert_eq!(form.questions[1].kind, AskQuestionKind::Multiple);
    }

    #[test]
    fn missing_questions_is_explained() {
        let error = parse_form("c3", &serde_json::json!({"question": "旧写法"})).unwrap_err();
        assert!(error.contains("questions 必给"), "{error}");
    }

    #[test]
    fn unknown_kind_names_the_question() {
        let error = parse_form(
            "c4",
            &serde_json::json!({"questions": [{"type": "slider", "prompt": "?"}]}),
        )
        .unwrap_err();
        assert!(error.contains("第 1 题"), "{error}");
        assert!(error.contains("slider"), "{error}");
    }

    #[test]
    fn text_question_with_options_is_rejected_by_validation() {
        let error = parse_form(
            "c5",
            &serde_json::json!({"questions": [{"type": "text", "prompt": "?", "options": ["A", "B"]}]}),
        )
        .unwrap_err();
        assert!(error.contains("填空题不该带选项"), "{error}");
    }
}
