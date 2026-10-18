//! 读侧**卡片与行为信号**（沉淀物与过程痕迹）。

use super::types::{CardRow, SignalRow};
use super::StateDb;

impl StateDb {
    /// 卡片列表（不含已撤下）。
    pub fn list_cards(&self, domain_id: &str) -> Result<Vec<CardRow>, String> {
        self.query_rows(
            "SELECT id, concept, one_line, anchor_node_id, source_grade, reason, origin,
                    doubt_flag, creator_role, creator_turn, creator_branch
             FROM card WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY reason, concept",
            domain_id,
            "卡片",
            |r| {
                Ok(CardRow {
                    id: r.get(0)?,
                    concept: r.get(1)?,
                    one_line: r.get(2)?,
                    anchor_node_id: r.get(3)?,
                    source_grade: r.get(4)?,
                    reason: r.get(5)?,
                    origin: r.get(6)?,
                    doubt_flag: r.get(7)?,
                    creator_role: r.get(8)?,
                    creator_turn: r.get(9)?,
                    creator_branch: r.get(10)?,
                })
            },
        )
    }

    /// 行为信号列表（调提示词与检查策略的依据）。
    pub fn list_signals(&self, domain_id: &str) -> Result<Vec<SignalRow>, String> {
        self.query_rows(
            "SELECT kind, category, detail, event_seq, created_at
             FROM behavior_signal WHERE domain_id = ?1 ORDER BY created_at, kind",
            domain_id,
            "信号",
            |r| {
                Ok(SignalRow {
                    kind: r.get(0)?,
                    category: r.get(1)?,
                    detail: r.get(2)?,
                    event_seq: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        )
    }
}
