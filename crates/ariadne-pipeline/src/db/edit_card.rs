//! 卡片处置（总体设计 5.4：门槛管 agent，**处置权归用户**——改 / 删 / 收纳）。
//!
//! 这些是**用户侧**操作：agent 侧的门槛在 `tools.rs` 的 `write_card`
//! （三类才落卡、查重、不得改写用户卡内容）。本层是用户对自己状态的全权。
//! 删除一律是 retire（进回收站、留痕、可恢复），硬删除不在本层。

use rusqlite::params;

use super::util::now_iso;
use super::StateDb;

impl StateDb {
    /// 改卡片的一句话表述（费曼的「一句话」是用户的声音，所以这里允许改写）。
    pub fn update_card_one_line(&self, card_id: &str, one_line: &str) -> Result<(), String> {
        let one_line = one_line.trim();
        if one_line.is_empty() {
            return Err("一句话表述不能为空".to_string());
        }
        let n = super::state::conn(self)
            .execute(
                "UPDATE card SET one_line = ?1, updated_at = ?2
                 WHERE id = ?3 AND retired_at IS NULL",
                params![one_line, now_iso(), card_id],
            )
            .map_err(|e| format!("改卡片失败: {e}"))?;
        if n == 0 {
            return Err(format!("卡片不存在或已撤下: {card_id}"));
        }
        Ok(())
    }

    /// 设置疑问标记。
    pub fn set_card_doubt(&self, card_id: &str, doubt: bool) -> Result<(), String> {
        let n = super::state::conn(self)
            .execute(
                "UPDATE card SET doubt_flag = ?1, updated_at = ?2
                 WHERE id = ?3 AND retired_at IS NULL",
                params![i64::from(doubt), now_iso(), card_id],
            )
            .map_err(|e| format!("改疑问标记失败: {e}"))?;
        if n == 0 {
            return Err(format!("卡片不存在或已撤下: {card_id}"));
        }
        Ok(())
    }

    /// 撤下卡片（可恢复）。
    pub fn retire_card(&self, card_id: &str, reason: &str) -> Result<(), String> {
        let n = super::state::conn(self)
            .execute(
                "UPDATE card SET retired_at = ?1, retire_reason = ?2, updated_at = ?1
                 WHERE id = ?3 AND retired_at IS NULL",
                params![now_iso(), reason, card_id],
            )
            .map_err(|e| format!("撤下卡片失败: {e}"))?;
        if n == 0 {
            return Err(format!("卡片不存在或已撤下: {card_id}"));
        }
        Ok(())
    }

    /// 恢复撤下的卡片；返回是否命中一条已撤下的记录。
    ///
    /// **同概念已有活跃卡时拒绝**：库级唯一索引只允许一张活跃卡（`docs/db-schema.sql` 的
    /// `idx_card_domain_concept_active`），硬恢复会撞约束——这里先给人能看懂的理由，
    /// 让用户决定撤下哪一张。
    pub fn restore_card(&self, card_id: &str) -> Result<bool, String> {
        let blocked: i64 = super::state::conn(self)
            .query_row(
                "SELECT COUNT(*) FROM card AS active
                 WHERE active.retired_at IS NULL
                   AND EXISTS (
                     SELECT 1 FROM card AS retired
                     WHERE retired.id = ?1 AND retired.retired_at IS NOT NULL
                       AND retired.domain_id = active.domain_id
                       AND retired.concept = active.concept
                   )",
                [card_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("查同名活跃卡失败: {e}"))?;
        if blocked > 0 {
            return Err("同名概念已有活跃卡片：先撤下它，再恢复这张".to_string());
        }
        let n = super::state::conn(self)
            .execute(
                "UPDATE card SET retired_at = NULL, retire_reason = NULL, updated_at = ?1
                 WHERE id = ?2 AND retired_at IS NOT NULL",
                params![now_iso(), card_id],
            )
            .map_err(|e| format!("恢复卡片失败: {e}"))?;
        Ok(n > 0)
    }
}
