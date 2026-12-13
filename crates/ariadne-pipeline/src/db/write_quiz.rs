//! 选择题作答写侧：每次「显示答案」追加一条历史。

use rusqlite::params;

use super::util::{new_id, now_iso};
use super::StateDb;

impl StateDb {
    /// 追加一次作答；`selected` 是 1 起的选项序号。
    pub fn add_quiz_attempt(
        &self,
        domain_id: &str,
        turn: u32,
        block_index: usize,
        question_hash: &str,
        selected: &[usize],
        correct: bool,
    ) -> Result<(), String> {
        let selected_json =
            serde_json::to_string(selected).map_err(|e| format!("序列化选项失败: {e}"))?;
        super::state::conn(self)
            .execute(
                "INSERT INTO quiz_attempt
                   (id, domain_id, turn, block_index, question_hash, selected_json,
                    correct, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    new_id("qza"),
                    domain_id,
                    i64::from(turn),
                    block_index as i64,
                    question_hash,
                    selected_json,
                    i64::from(correct),
                    now_iso(),
                ],
            )
            .map_err(|e| format!("写作答失败: {e}"))?;
        Ok(())
    }
}
