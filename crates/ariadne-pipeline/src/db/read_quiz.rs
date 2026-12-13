//! 选择题作答历史读侧：按轮取，旧 → 新；同题最新一条就是当前作答。

use rusqlite::params;

use super::{QuizAttemptRow, StateDb};

impl StateDb {
    /// 某一轮的全部作答记录（旧 → 新）。
    pub fn quiz_attempts_for_turn(
        &self,
        domain_id: &str,
        turn: u32,
    ) -> Result<Vec<QuizAttemptRow>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT block_index, question_hash, selected_json, correct, created_at
                 FROM quiz_attempt
                 WHERE domain_id = ?1 AND turn = ?2
                 ORDER BY rowid",
            )
            .map_err(|e| format!("准备作答查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id, i64::from(turn)], |row| {
                let selected_json: String = row.get(2)?;
                Ok(QuizAttemptRow {
                    block_index: row.get::<_, i64>(0)? as usize,
                    question_hash: row.get(1)?,
                    selected: serde_json::from_str(&selected_json).unwrap_or_default(),
                    correct: row.get::<_, i64>(3)? != 0,
                    created_at: row.get(4)?,
                })
            })
            .map_err(|e| format!("读作答失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("读作答失败: {e}"))
    }
}
