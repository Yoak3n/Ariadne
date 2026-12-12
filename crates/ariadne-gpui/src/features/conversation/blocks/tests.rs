//! 教学块渲染的纯逻辑测试：tone 映射、柱高、标签截断、判分、全文行号。

use ariadne_pipeline::chat::blocks::CalloutTone;

use super::callout::tone_color;
use super::chart::{bar_heights, format_value, truncate_label, BAR_AREA};
use super::quiz::{grade, option_state, Grade, OptionState};
use super::view::absolute_selection_span;
use crate::theme;

#[test]
fn tone_maps_to_semantic_colors() {
    let pal = theme::palette(true);
    assert_eq!(tone_color(CalloutTone::Insight, &pal), pal.info);
    assert_eq!(tone_color(CalloutTone::Pitfall, &pal), pal.warning);
    assert_eq!(tone_color(CalloutTone::Analogy, &pal), pal.accent);
    assert_eq!(tone_color(CalloutTone::Note, &pal), pal.line);
}

#[test]
fn bar_height_is_normalized_to_the_maximum() {
    let heights = bar_heights(&[50.0, 100.0]);
    assert_eq!(heights, [BAR_AREA / 2.0, BAR_AREA]);
    assert!(bar_heights(&[1.0, 100.0])[0] >= 2.0, "正数至少 2px");
    assert_eq!(bar_heights(&[0.0, -5.0]), [0.0, 0.0], "0 / 负数不画柱");
    assert_eq!(bar_heights(&[]), Vec::<f32>::new());
}

#[test]
fn labels_are_truncated_by_characters() {
    assert_eq!(truncate_label("一月", 6), "一月");
    assert_eq!(truncate_label("一二三四五六", 6), "一二三四五六");
    assert_eq!(truncate_label("一二三四五六七", 6), "一二三四五…");
    assert_eq!(truncate_label("😀😀😀😀", 3), "😀😀…", "按字符不按字节");
}

#[test]
fn values_drop_the_trailing_zero() {
    assert_eq!(format_value(86.0), "86");
    assert_eq!(format_value(92.5), "92.5");
}

#[test]
fn option_state_prioritizes_reveal() {
    assert_eq!(option_state(1, &[1], &[1], false), OptionState::Selected);
    assert_eq!(option_state(2, &[1], &[1], false), OptionState::Neutral);
    assert_eq!(option_state(1, &[1], &[1], true), OptionState::Correct);
    assert_eq!(option_state(2, &[2], &[1], true), OptionState::Wrong);
    assert_eq!(option_state(2, &[], &[1], true), OptionState::Neutral);
}

#[test]
fn grade_needs_exact_match() {
    assert_eq!(grade(&[], &[1]), Grade::Unanswered);
    assert_eq!(grade(&[1], &[1]), Grade::Correct);
    assert_eq!(grade(&[1, 2], &[2, 1]), Grade::Correct, "多选与顺序无关");
    assert_eq!(grade(&[1, 2], &[1]), Grade::Wrong);
    assert_eq!(grade(&[2], &[1]), Grade::Wrong);
}

/// 块起始行 + 块内选区 → 全文行号（选段引用仍指向原文）。
#[test]
fn block_selection_maps_to_whole_reply_lines() {
    let block = "第一行\n第二行\n第三行";
    let start = block.find("第二行").unwrap();
    let end = start + "第二行".len();
    assert_eq!(
        absolute_selection_span(block, 10, start..end),
        Some((11, 11))
    );
    assert_eq!(absolute_selection_span(block, 1, start..end), Some((2, 2)));
    assert_eq!(absolute_selection_span(block, 10, 0..0), Some((10, 10)));
}
