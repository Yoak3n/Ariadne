//! 用户笔记读侧：按轮取（课程级笔记 `turn IS NULL` 以后再加）。

use rusqlite::params;

use super::{NoteRow, StateDb};

impl StateDb {
    /// 某一轮的全部笔记（旧 → 新；retired 不返回）。
    pub fn notes_for_turn(&self, domain_id: &str, turn: u32) -> Result<Vec<NoteRow>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT id, turn, branch, quote, body, line_start, line_end, created_at
                 FROM note
                 WHERE domain_id = ?1 AND turn = ?2 AND retired_at IS NULL
                 ORDER BY rowid",
            )
            .map_err(|e| format!("准备笔记查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id, i64::from(turn)], |row| {
                Ok(NoteRow {
                    id: row.get(0)?,
                    turn: row.get::<_, Option<i64>>(1)?.map(|value| value as u32),
                    branch: row.get(2)?,
                    quote: row.get(3)?,
                    body: row.get(4)?,
                    line_start: row.get::<_, Option<i64>>(5)?.map(|value| value as usize),
                    line_end: row.get::<_, Option<i64>>(6)?.map(|value| value as usize),
                    created_at: row.get(7)?,
                })
            })
            .map_err(|e| format!("读笔记失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("读笔记失败: {e}"))
    }
}
