//! 教学块解析 / 降级 / 行号 / 上限的集成测试。

use super::parse::{parse, parse_final};
use super::plain::to_plain_text;
use super::types::{quiz_fingerprint, Block, CalloutTone, ChartKind, QuizMode, QuizSpec};
use super::validate::{MAX_BLOCKS, MAX_PROTOCOL_BYTES};

/// 第 `index` 个块（越界直接失败，测试里当断言用）。
fn block(parsed: &super::types::ParsedReply, index: usize) -> &Block {
    parsed
        .blocks
        .get(index)
        .unwrap_or_else(|| panic!("没有第 {index} 个块"))
}

#[test]
fn plain_markdown_is_one_block() {
    let source = "## 标题\n\n正文";
    let parsed = parse(source);
    assert_eq!(parsed.blocks.len(), 1);
    assert!(!parsed.partial);
    let Block::Markdown { text, span } = block(&parsed, 0) else {
        panic!("应是 Markdown 块");
    };
    assert_eq!(text, source);
    assert_eq!(span.line, 1);
    assert_eq!(span.byte, 0..source.len());
}

#[test]
fn callout_tones_and_missing_attr() {
    for (attr, tone) in [
        ("insight", CalloutTone::Insight),
        ("pitfall", CalloutTone::Pitfall),
        ("analogy", CalloutTone::Analogy),
        ("note", CalloutTone::Note),
    ] {
        let source = format!(":::callout {attr}\n一句话\n:::");
        let parsed = parse(&source);
        let Block::Callout {
            tone: parsed_tone,
            text,
            ..
        } = block(&parsed, 0)
        else {
            panic!("应是 callout：{source}");
        };
        assert_eq!(*parsed_tone, tone);
        assert_eq!(text, "一句话");
    }

    let parsed = parse(":::callout\n没有语气\n:::");
    let Block::Callout { tone, .. } = block(&parsed, 0) else {
        panic!("缺省语气也应解析");
    };
    assert_eq!(*tone, CalloutTone::Note);
}

#[test]
fn callout_body_may_contain_a_code_fence_with_colons() {
    let source = ":::callout note\n示例：\n```rust\n:::\n```\n:::\n";
    let parsed = parse(source);
    let Block::Callout { text, .. } = block(&parsed, 0) else {
        panic!("围栏里的 ::: 不能关闭 callout");
    };
    assert!(text.contains("```rust"), "{text}");
    assert_eq!(parsed.blocks.len(), 1);
}

#[test]
fn colons_inside_plain_code_fence_are_not_directives() {
    let source = "```text\n:::\n```\n";
    let parsed = parse(source);
    assert_eq!(parsed.blocks.len(), 1);
    assert!(matches!(block(&parsed, 0), Block::Markdown { .. }));
}

#[test]
fn quiz_single_and_multi_parse_into_specs() {
    let single = ":::quiz single\nquestion: 选哪个？\noptions:\n- A 甲\n- B 乙\nanswer: 2\nexplain: 乙对。\n:::";
    let parsed = parse(single);
    let Block::Quiz { spec, .. } = block(&parsed, 0) else {
        panic!("应是 quiz");
    };
    assert_eq!(spec.options, ["A 甲", "B 乙"]);
    assert_eq!(spec.answer, [2]);
    assert_eq!(spec.explain.as_deref(), Some("乙对。"));

    let multi = ":::quiz multi\nquestion: 多选\noptions:\n- 甲\n- 乙\n- 丙\nanswer: 1,3\n:::";
    let parsed = parse(multi);
    let Block::Quiz { spec, .. } = block(&parsed, 0) else {
        panic!("应是 quiz");
    };
    assert_eq!(spec.answer, [1, 3]);
}

#[test]
fn quiz_bad_fields_degrade_to_invalid() {
    for source in [
        // 缺 question
        ":::quiz single\noptions:\n- A\n- B\nanswer: 1\n:::",
        // 缺 options
        ":::quiz single\nquestion: 题\nanswer: 1\n:::",
        // 缺 answer
        ":::quiz single\nquestion: 题\noptions:\n- A\n- B\n:::",
        // answer 越界
        ":::quiz single\nquestion: 题\noptions:\n- A\n- B\nanswer: 3\n:::",
        // single 多答案
        ":::quiz single\nquestion: 题\noptions:\n- A\n- B\nanswer: 1,2\n:::",
    ] {
        let parsed = parse(source);
        assert!(
            matches!(block(&parsed, 0), Block::Invalid { .. }),
            "应降级：{source}"
        );
        assert!(!parsed.warnings.is_empty());
    }
}

#[test]
fn chart_parses_and_keeps_units() {
    let source = ":::chart bar\ntitle: 营收\nlabels: 1月 | 2月\nvalues: 86 | 92.5\nunit: 万元\n:::";
    let parsed = parse(source);
    let Block::Chart { spec, .. } = block(&parsed, 0) else {
        panic!("应是 chart");
    };
    assert_eq!(spec.kind, ChartKind::Bar);
    assert_eq!(spec.title.as_deref(), Some("营收"));
    assert_eq!(spec.values, [86.0, 92.5]);
    assert_eq!(spec.unit.as_deref(), Some("万元"));
}

#[test]
fn chart_bad_data_degrades_to_invalid() {
    for source in [
        // 长度不一致
        ":::chart bar\nlabels: a | b | c\nvalues: 1 | 2\n:::",
        // 非数字
        ":::chart bar\nlabels: a | b\nvalues: 1 | x\n:::",
        // 空数组
        ":::chart bar\nlabels:\nvalues:\n:::",
        // 线图本批不支持
        ":::chart line\nlabels: a | b\nvalues: 1 | 2\n:::",
        // 点数不足
        ":::chart bar\nlabels: a\nvalues: 1\n:::",
    ] {
        let parsed = parse(source);
        assert!(
            matches!(block(&parsed, 0), Block::Invalid { .. }),
            "应降级：{source}"
        );
    }
}

#[test]
fn unknown_type_becomes_invalid_and_keeps_raw_text() {
    let source = ":::diagram flow\nA → B\n:::";
    let parsed = parse(source);
    let Block::Invalid { kind, raw, .. } = block(&parsed, 0) else {
        panic!("未知类型应降级");
    };
    assert_eq!(kind, "diagram");
    assert_eq!(raw, source);
    assert!(parsed.warnings[0].detail.contains("diagram"));
}

#[test]
fn unclosed_block_is_partial_until_final() {
    let source = ":::callout insight\n写到一半";
    let streaming = parse(source);
    assert!(streaming.partial);
    assert!(matches!(block(&streaming, 0), Block::Partial { .. }));

    let at_rest = parse_final(source);
    assert!(!at_rest.partial);
    assert!(matches!(block(&at_rest, 0), Block::Invalid { .. }));
    assert!(at_rest.warnings.iter().any(|w| w.detail.contains("未闭合")));
}

#[test]
fn empty_block_is_dropped_without_warning() {
    let parsed = parse(":::callout insight\n\n:::");
    assert!(parsed.blocks.is_empty());
    assert!(parsed.warnings.is_empty());
    assert!(!parsed.partial);
}

#[test]
fn stray_closing_line_stays_markdown() {
    let parsed = parse("前文\n:::\n后文");
    assert_eq!(parsed.blocks.len(), 1);
    let Block::Markdown { text, .. } = block(&parsed, 0) else {
        panic!("游离的 ::: 应留在正文");
    };
    assert!(text.contains(":::"));
}

#[test]
fn indented_directive_is_not_a_directive() {
    let parsed = parse("  :::callout insight\n正文\n  :::");
    assert_eq!(parsed.blocks.len(), 1);
    assert!(matches!(block(&parsed, 0), Block::Markdown { .. }));
}

#[test]
fn crlf_and_unicode_keep_line_numbers_and_byte_spans() {
    let source = "前言 🚀\r\n\r\n:::callout insight\r\n中文正文 😀\r\n:::\r\n";
    let parsed = parse(source);
    assert_eq!(parsed.blocks.len(), 2);
    let Block::Callout { text, span, .. } = block(&parsed, 1) else {
        panic!("应是 callout");
    };
    assert_eq!(text, "中文正文 😀");
    assert_eq!(span.line, 3);
    let start = source.find(":::callout").unwrap();
    assert_eq!(span.byte.start, start);
    assert_eq!(
        &source[span.byte.clone()],
        ":::callout insight\r\n中文正文 😀\r\n:::\r\n"
    );
}

#[test]
fn block_after_markdown_reports_its_source_line() {
    let source = "第一行\n\n:::callout note\n第二块\n:::\n";
    let parsed = parse(source);
    assert_eq!(parsed.blocks.len(), 2);
    assert_eq!(block(&parsed, 1).span().line, 3);
}

#[test]
fn block_count_is_capped() {
    let mut source = String::new();
    for index in 0..MAX_BLOCKS + 1 {
        source.push_str(&format!(":::callout note\n第 {index} 块\n:::\n"));
    }
    let parsed = parse(&source);
    assert_eq!(parsed.blocks.len(), MAX_BLOCKS + 1);
    assert!(matches!(block(&parsed, MAX_BLOCKS), Block::Invalid { .. }));
    assert!(parsed
        .warnings
        .iter()
        .any(|w| w.detail.contains("块数超过上限")));
}

#[test]
fn callout_over_the_size_limit_degrades() {
    let body = "x".repeat(4 * 1024 + 1);
    let source = format!(":::callout note\n{body}\n:::");
    let parsed = parse(&source);
    assert!(matches!(block(&parsed, 0), Block::Invalid { .. }));
}

#[test]
fn protocol_byte_budget_degrades_the_rest_to_markdown() {
    let body = "x".repeat(4096);
    let mut source = String::new();
    for _ in 0..8 {
        source.push_str(&format!(":::callout note\n{body}\n:::\n"));
    }
    let parsed = parse(&source);
    let last = parsed.blocks.last().unwrap();
    assert!(
        matches!(last, Block::Invalid { .. }),
        "总量超出后剩余块应降级：{last:?}"
    );
    assert!(parsed.warnings.iter().any(|w| w
        .detail
        .contains(&format!("{} KB", MAX_PROTOCOL_BYTES / 1024))));
}

#[test]
fn quiz_fingerprint_is_stable_and_changes_with_content() {
    let spec = QuizSpec {
        mode: QuizMode::Single,
        question: "下面哪个说法是对的？".into(),
        options: vec!["A".into(), "B".into()],
        answer: vec![2],
        explain: None,
    };
    let same = spec.clone();
    assert_eq!(quiz_fingerprint(&spec), quiz_fingerprint(&same));

    let mut changed = spec.clone();
    changed.options[1] = "C".into();
    assert_ne!(
        quiz_fingerprint(&spec),
        quiz_fingerprint(&changed),
        "选项变了，旧作答不能套到新题上"
    );
}

#[test]
fn plain_text_of_a_full_reply_has_no_block_syntax() {
    let source = "## 为什么\n\n:::callout insight\n只算一次。\n:::\n\n:::chart bar\ntitle: 命中率\nlabels: 内存 | Redis\nvalues: 92 | 78\nunit: %\n:::\n\n:::quiz single\nquestion: 选哪个？\noptions:\n- A\n- B\nanswer: 1\nexplain: 甲对。\n:::";
    let plain = to_plain_text(source);
    assert!(plain.contains("## 为什么"));
    assert!(plain.contains("只算一次。"));
    assert!(plain.contains("【图表】命中率（内存 92、Redis 78；单位：%）"));
    assert!(plain.contains("【答案】1. A"));
    assert!(!plain.contains(":::"), "摘要里不能带块语法：{plain}");
}
