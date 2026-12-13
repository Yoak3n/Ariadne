//! 一轮的附属数据：用户笔记 + 选择题作答历史（轮详情载入用）。

use std::path::Path;

use ariadne_pipeline::db::{NoteRow, QuizAttemptRow};

use super::open_db;

/// 一轮的附属数据。
pub struct TurnExtras {
    pub notes: Vec<NoteRow>,
    pub quiz: Vec<QuizAttemptRow>,
}

/// 一轮的笔记与作答（一次开库）。
pub fn turn_extras(db_path: &Path, domain_id: &str, turn: u32) -> Result<TurnExtras, String> {
    let db = open_db(db_path)?;
    Ok(TurnExtras {
        notes: db.notes_for_turn(domain_id, turn)?,
        quiz: db.quiz_attempts_for_turn(domain_id, turn)?,
    })
}

/// 落一条选段笔记。
#[allow(clippy::too_many_arguments)]
pub fn add_note(
    db_path: &Path,
    domain_id: &str,
    turn: Option<u32>,
    branch: Option<&str>,
    quote: &str,
    body: &str,
    line_start: Option<usize>,
    line_end: Option<usize>,
) -> Result<NoteRow, String> {
    open_db(db_path)?.add_note(domain_id, turn, branch, quote, body, line_start, line_end)
}

/// 追加一次选择题作答。
pub fn add_quiz_attempt(
    db_path: &Path,
    domain_id: &str,
    turn: u32,
    block_index: usize,
    question_hash: &str,
    selected: &[usize],
    correct: bool,
) -> Result<(), String> {
    open_db(db_path)?.add_quiz_attempt(
        domain_id,
        turn,
        block_index,
        question_hash,
        selected,
        correct,
    )
}
