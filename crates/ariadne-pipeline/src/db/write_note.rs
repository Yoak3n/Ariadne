//! 用户笔记写侧：选段 + 自己的话。

use rusqlite::params;

use super::util::{new_id, now_iso};
use super::{NoteRow, StateDb};

impl StateDb {
    /// 落一条笔记；原文必填，正文可空（只有摘录）。
    #[allow(clippy::too_many_arguments)]
    pub fn add_note(
        &self,
        domain_id: &str,
        turn: Option<u32>,
        branch: Option<&str>,
        quote: &str,
        body: &str,
        line_start: Option<usize>,
        line_end: Option<usize>,
    ) -> Result<NoteRow, String> {
        let quote = quote.trim();
        if quote.is_empty() {
            return Err("笔记的原文不能为空".to_string());
        }
        let body = body.trim();
        let id = new_id("note");
        let now = now_iso();
        super::state::conn(self)
            .execute(
                "INSERT INTO note
                   (id, domain_id, turn, branch, quote, body, line_start, line_end,
                    created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
                params![
                    id,
                    domain_id,
                    turn.map(i64::from),
                    branch,
                    quote,
                    body,
                    line_start.map(|value| value as i64),
                    line_end.map(|value| value as i64),
                    now,
                ],
            )
            .map_err(|e| format!("写笔记失败: {e}"))?;
        Ok(NoteRow {
            id,
            turn,
            branch: branch.map(str::to_string),
            quote: quote.to_string(),
            body: body.to_string(),
            line_start,
            line_end,
            created_at: now,
        })
    }
}
