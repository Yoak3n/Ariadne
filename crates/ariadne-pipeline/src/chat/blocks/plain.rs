//! 块 → 纯文本：摘要、收束、课程修订读的是人话，不是 `:::` 语法。
//!
//! Markdown 原样；callout 保正文；quiz 保留题干 / 选项 / 答案 / 解释；
//! chart 压成一行；坏块与未闭合块保留原文（内容不能丢）。

use super::parse::parse_final;
use super::types::{Block, ChartSpec, QuizSpec};

/// 把一条教学回复投影成纯文本（各块之间空一行）。
pub fn to_plain_text(source: &str) -> String {
    let parsed = parse_final(source);
    let mut parts: Vec<String> = Vec::new();
    for block in parsed.blocks {
        let part = match block {
            Block::Markdown { text, .. } | Block::Callout { text, .. } => text.trim().to_string(),
            Block::Quiz { spec, .. } => quiz_text(&spec),
            Block::Chart { spec, .. } => chart_text(&spec),
            Block::Invalid { raw, .. } | Block::Partial { raw, .. } => raw.trim().to_string(),
        };
        if !part.is_empty() {
            parts.push(part);
        }
    }
    parts.join("\n\n")
}

fn quiz_text(spec: &QuizSpec) -> String {
    let mut lines = vec![format!("【题】{}", spec.question)];
    for (index, option) in spec.options.iter().enumerate() {
        lines.push(format!("{}. {option}", index + 1));
    }
    let answer = spec
        .answer
        .iter()
        .filter_map(|number| {
            spec.options
                .get(number.saturating_sub(1))
                .map(|option| format!("{number}. {option}"))
        })
        .collect::<Vec<_>>()
        .join("；");
    lines.push(format!("【答案】{answer}"));
    if let Some(explain) = &spec.explain {
        lines.push(format!("【解释】{explain}"));
    }
    lines.join("\n")
}

fn chart_text(spec: &ChartSpec) -> String {
    let points = spec
        .labels
        .iter()
        .zip(&spec.values)
        .map(|(label, value)| format!("{label} {value}"))
        .collect::<Vec<_>>()
        .join("、");
    let title = spec.title.as_deref().unwrap_or("图表");
    match &spec.unit {
        Some(unit) => format!("【图表】{title}（{points}；单位：{unit}）"),
        None => format!("【图表】{title}（{points}）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_markdown_survives_unchanged() {
        let text = "## 标题\n\n一段正文。\n\n```rust\nfn main() {}\n```";
        assert_eq!(to_plain_text(text), text);
    }

    #[test]
    fn callout_keeps_its_body_without_syntax() {
        let text = "前言\n\n:::callout insight\n缓存是**只算一次**。\n:::\n\n后记";
        let plain = to_plain_text(text);
        assert_eq!(plain, "前言\n\n缓存是**只算一次**。\n\n后记");
    }

    #[test]
    fn quiz_becomes_labelled_text() {
        let text = ":::quiz single\nquestion: 选哪个？\noptions:\n- A 甲\n- B 乙\nanswer: 2\nexplain: 乙对。\n:::";
        let plain = to_plain_text(text);
        assert!(plain.contains("【题】选哪个？"));
        assert!(plain.contains("1. A 甲"));
        assert!(plain.contains("【答案】2. B 乙"));
        assert!(plain.contains("【解释】乙对。"));
        assert!(!plain.contains(":::"));
    }

    #[test]
    fn chart_becomes_one_compact_line() {
        let text = ":::chart bar\ntitle: 营收\nlabels: 1月 | 2月\nvalues: 86 | 92\nunit: 万元\n:::";
        let plain = to_plain_text(text);
        assert_eq!(plain, "【图表】营收（1月 86、2月 92；单位：万元）");
        assert!(!plain.contains(":::"));
    }

    #[test]
    fn invalid_block_keeps_the_raw_text() {
        let text = ":::quiz single\nquestion: 缺答案\noptions:\n- A\n- B\n:::";
        let plain = to_plain_text(text);
        assert!(plain.contains(":::quiz single"), "坏块原文不能丢：{plain}");
    }
}
