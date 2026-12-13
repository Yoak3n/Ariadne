//! 收束输入里的用户输入：选段笔记 + 选择题作答历史。
//!
//! 两者落在库里、不在会话 JSONL 里；收束时按轮号取出来，附到对应支线的互动后面。

use std::collections::HashMap;
use std::path::Path;

use crate::chat::blocks::{self, Block};
use crate::chat::tree::TRUNK_ID;
use crate::db::{NoteRow, QuizAttemptRow, StateDb};

use super::run::SectionRef;

/// 本节用户自己的输入：笔记 + 选择题作答，按支线归组。
pub fn user_input_lines(
    section: &SectionRef,
    db_path: &Path,
    turn_branch: &HashMap<u32, Option<String>>,
    assistant_by_turn: &HashMap<u32, String>,
) -> HashMap<Option<String>, Vec<String>> {
    let mut out: HashMap<Option<String>, Vec<String>> = HashMap::new();
    let Ok(db) = StateDb::open(db_path) else {
        return out;
    };
    let mut turns: Vec<u32> = turn_branch.keys().copied().collect();
    turns.sort_unstable();
    for turn in turns {
        let branch = normalize_branch(turn_branch.get(&turn).cloned().flatten());
        if let Ok(notes) = db.notes_for_turn(&section.domain_id, turn) {
            for note in notes {
                let note_branch = normalize_branch(note.branch.clone().or_else(|| branch.clone()));
                out.entry(note_branch)
                    .or_default()
                    .push(note_line(turn, &note));
            }
        }
        if let Ok(attempts) = db.quiz_attempts_for_turn(&section.domain_id, turn) {
            for (attempt, count) in latest_attempts(attempts) {
                let line = quiz_line(turn, &attempt, count, assistant_by_turn.get(&turn));
                out.entry(branch.clone()).or_default().push(line);
            }
        }
    }
    out
}

/// 主干在事件里是 `None`，笔记表里存的是 `"trunk"`；统一成 `None`。
fn normalize_branch(branch: Option<String>) -> Option<String> {
    match branch.as_deref() {
        None | Some(TRUNK_ID) => None,
        Some(_) => branch,
    }
}

/// 同题多次作答只取最新一次，并记次数。
fn latest_attempts(rows: Vec<QuizAttemptRow>) -> Vec<(QuizAttemptRow, usize)> {
    let mut map: HashMap<(usize, String), (QuizAttemptRow, usize)> = HashMap::new();
    for row in rows {
        let key = (row.block_index, row.question_hash.clone());
        let entry = map.entry(key).or_insert_with(|| (row.clone(), 0));
        entry.0 = row;
        entry.1 += 1;
    }
    let mut out: Vec<_> = map.into_values().collect();
    out.sort_by_key(|(attempt, _)| attempt.block_index);
    out
}

/// 一条笔记在收束输入里的可读行。
fn note_line(turn: u32, note: &NoteRow) -> String {
    let body = if note.body.trim().is_empty() {
        "（只有摘录）".to_string()
    } else {
        clip(note.body.trim(), 300)
    };
    format!(
        "我的笔记（第 {turn} 轮）：原句「{}」；我的理解：{body}",
        clip(note.quote.trim(), 200)
    )
}

/// 一次选择题作答在收束输入里的可读行。
fn quiz_line(
    turn: u32,
    attempt: &QuizAttemptRow,
    attempts: usize,
    assistant: Option<&String>,
) -> String {
    let spec = assistant.and_then(|text| {
        let parsed = blocks::parse_final(text);
        match parsed.blocks.get(attempt.block_index) {
            Some(Block::Quiz { spec, .. })
                if blocks::quiz_fingerprint(spec) == attempt.question_hash =>
            {
                Some(spec.clone())
            }
            _ => None,
        }
    });
    let (label, selected) = match spec {
        Some(spec) => {
            let selected = attempt
                .selected
                .iter()
                .filter_map(|number| {
                    spec.options
                        .get(number.saturating_sub(1))
                        .map(|option| format!("{number}. {option}"))
                })
                .collect::<Vec<_>>()
                .join("；");
            (clip(&spec.question, 160), selected)
        }
        None => (
            format!("第 {} 题", attempt.block_index + 1),
            attempt
                .selected
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join("、"),
        ),
    };
    let verdict = if attempt.correct { "答对" } else { "答错" };
    let count = if attempts > 1 {
        format!("（共作答 {attempts} 次）")
    } else {
        String::new()
    };
    format!("选择题（第 {turn} 轮）：{label}；我选：{selected}；{verdict}{count}")
}

/// 按字符数截断（不劈半个中文）。
fn clip(text: &str, cap: usize) -> String {
    if text.chars().count() <= cap {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(cap).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_line_keeps_quote_and_user_words() {
        let note = NoteRow {
            id: "note_1".into(),
            turn: Some(3),
            branch: None,
            quote: "极限的定义".into(),
            body: "我理解成趋近但不一定到达".into(),
            line_start: Some(12),
            line_end: Some(13),
            created_at: String::new(),
        };
        let line = note_line(3, &note);
        assert!(line.contains("极限的定义"));
        assert!(line.contains("趋近但不一定到达"));
    }

    #[test]
    fn quiz_line_uses_the_question_and_the_selected_option() {
        let source =
            ":::quiz single\nquestion: 选哪个？\noptions:\n- 甲\n- 乙\nanswer: 2\nexplain: 乙对。\n:::";
        let parsed = blocks::parse_final(source);
        let Block::Quiz { spec, .. } = &parsed.blocks[0] else {
            panic!("应是 quiz 块");
        };
        let attempt = QuizAttemptRow {
            block_index: 0,
            question_hash: blocks::quiz_fingerprint(spec),
            selected: vec![1],
            correct: false,
            created_at: String::new(),
        };
        let line = quiz_line(3, &attempt, 2, Some(&source.to_string()));
        assert!(line.contains("选哪个？"));
        assert!(line.contains("1. 甲"), "用户选的选项要带上原文：{line}");
        assert!(line.contains("答错"));
        assert!(line.contains("共作答 2 次"));
    }

    #[test]
    fn latest_attempts_keep_one_row_per_question() {
        let row = |selected: Vec<usize>, correct: bool| QuizAttemptRow {
            block_index: 1,
            question_hash: "h".into(),
            selected,
            correct,
            created_at: String::new(),
        };
        let out = latest_attempts(vec![row(vec![1], false), row(vec![2], true)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0.selected, vec![2], "最新一次作答");
        assert!(out[0].0.correct);
        assert_eq!(out[0].1, 2);
    }
}
