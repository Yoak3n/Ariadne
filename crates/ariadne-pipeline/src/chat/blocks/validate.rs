//! 教学块校验入口：数量 / 总量上限与 callout；quiz / chart 各自成文件。
//!
//! 校验器分层原则（同图谱）：只拒「写了但写错」，空块由解析层直接丢弃。

use super::types::CalloutTone;
use super::{validate_chart, validate_quiz};

/// 单条回复最多块数（含坏块与未闭合块）。
pub(crate) const MAX_BLOCKS: usize = 24;
/// 整条回复块协议总字节；超出后剩余指令按 Markdown 降级。
pub(crate) const MAX_PROTOCOL_BYTES: usize = 32 * 1024;

const MAX_CALLOUT_BYTES: usize = 4 * 1024;

/// 通过校验的块内容（位置与原文由解析层补齐）。
#[derive(Debug)]
pub(crate) enum ValidBlock {
    Callout { tone: CalloutTone, text: String },
    Quiz(super::types::QuizSpec),
    Chart(super::types::ChartSpec),
}

/// 按 type 校验一个闭合块；`Err` 是降级原因（进 warnings，原文照常显示）。
pub(crate) fn validate(kind: &str, attr: Option<&str>, body: &str) -> Result<ValidBlock, String> {
    match kind.to_ascii_lowercase().as_str() {
        "callout" => callout(attr, body),
        "quiz" => validate_quiz::quiz(attr, body),
        "chart" => validate_chart::chart(attr, body),
        _ => Err(format!("未知教学块类型「{kind}」")),
    }
}

fn callout(attr: Option<&str>, body: &str) -> Result<ValidBlock, String> {
    let tone = CalloutTone::parse(attr)
        .ok_or_else(|| format!("callout 语气「{}」不认识", attr.unwrap_or("")))?;
    let text = body.trim().to_string();
    if text.len() > MAX_CALLOUT_BYTES {
        return Err(format!("callout 正文超过 {} KB", MAX_CALLOUT_BYTES / 1024));
    }
    Ok(ValidBlock::Callout { tone, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callout_defaults_to_note_and_rejects_unknown_tone() {
        assert!(matches!(
            validate("callout", None, "正文").unwrap(),
            ValidBlock::Callout {
                tone: CalloutTone::Note,
                ..
            }
        ));
        assert!(validate("callout", Some("insight"), "正文").is_ok());
        assert!(validate("callout", Some("warning"), "正文").is_err());
    }

    #[test]
    fn quiz_needs_question_options_and_answer() {
        assert!(validate(
            "quiz",
            Some("single"),
            "question: 题\noptions:\n- A\n- B\nanswer: 1"
        )
        .is_ok());
        assert!(validate("quiz", Some("single"), "options:\n- A\n- B\nanswer: 1").is_err());
        assert!(validate(
            "quiz",
            Some("single"),
            "question: 题\noptions:\n- A\nanswer: 1"
        )
        .is_err());
        assert!(validate("quiz", Some("single"), "question: 题\noptions:\n- A\n- B").is_err());
    }

    #[test]
    fn quiz_answer_must_be_in_range_and_match_mode() {
        let base = "question: 题\noptions:\n- A\n- B\nanswer: ";
        assert!(validate("quiz", Some("single"), &format!("{base}3")).is_err());
        assert!(validate("quiz", Some("single"), &format!("{base}0")).is_err());
        assert!(validate("quiz", Some("single"), &format!("{base}1,2")).is_err());
        assert!(validate("quiz", Some("multi"), &format!("{base}1,2")).is_ok());
        assert!(validate("quiz", Some("multi"), &format!("{base}1,1")).is_err());
    }

    #[test]
    fn chart_checks_lengths_and_numbers() {
        let body = "labels: a | b\nvalues: 1 | 2";
        assert!(validate("chart", Some("bar"), body).is_ok());
        assert!(validate("chart", Some("bar"), "labels: a | b | c\nvalues: 1 | 2").is_err());
        assert!(validate("chart", Some("bar"), "labels: a | b\nvalues: 1 | x").is_err());
        assert!(validate("chart", Some("bar"), "labels: a | b\nvalues: 1 | inf").is_err());
        assert!(validate("chart", Some("line"), body).is_err());
    }

    #[test]
    fn chart_point_count_is_bounded() {
        assert!(validate("chart", Some("bar"), "labels: a\nvalues: 1").is_err());
        let too_many = format!(
            "labels: {}\nvalues: {}",
            (0..13)
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(" | "),
            vec!["1"; 13].join(" | ")
        );
        assert!(validate("chart", Some("bar"), &too_many).is_err());
    }

    #[test]
    fn unknown_type_is_rejected_with_its_name() {
        let err = validate("diagram", None, "x").unwrap_err();
        assert!(err.contains("diagram"), "{err}");
    }
}
