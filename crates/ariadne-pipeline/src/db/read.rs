//! 读侧**聚合**：11 表概览、卡片分布、领域快照、回收站，以及行查询样板。
//!
//! 单表列表按主题分在 [`super::read_graph`]（图谱与路径）与
//! [`super::read_card`]（卡片与信号）；领域解析在 [`super::read_domain`]。

use rusqlite::params;

use super::types::{Bucket, Overview, RetiredCard, RetiredNode, Snapshot, Trash};
use super::StateDb;

impl StateDb {
    /// 领域概览：11 张表行数一次取齐（框架连通性自检 + 验收计数）。
    pub fn overview(&self, domain_id: &str) -> Result<Overview, String> {
        let count = |sql: &str| -> Result<i64, String> {
            self.conn
                .query_row(sql, params![domain_id], |r| r.get(0))
                .map_err(|e| format!("统计失败: {e}"))
        };
        Ok(Overview {
            domain: count("SELECT COUNT(*) FROM domain WHERE id = ?1")?,
            node: count("SELECT COUNT(*) FROM node WHERE domain_id = ?1")?,
            edge: count("SELECT COUNT(*) FROM edge WHERE domain_id = ?1")?,
            source: count("SELECT COUNT(*) FROM source WHERE domain_id = ?1")?,
            node_source: count(
                "SELECT COUNT(*) FROM node_source ns
                 JOIN node n ON n.id = ns.node_id WHERE n.domain_id = ?1",
            )?,
            term: count("SELECT COUNT(*) FROM term WHERE domain_id = ?1")?,
            term_prereq: count(
                "SELECT COUNT(*) FROM term_prereq tp
                 JOIN term t ON t.id = tp.term_id WHERE t.domain_id = ?1",
            )?,
            path_state: count("SELECT COUNT(*) FROM path_state WHERE domain_id = ?1")?,
            path_entry: count("SELECT COUNT(*) FROM path_entry WHERE domain_id = ?1")?,
            behavior_signal: count("SELECT COUNT(*) FROM behavior_signal WHERE domain_id = ?1")?,
            card: count("SELECT COUNT(*) FROM card WHERE domain_id = ?1")?,
        })
    }

    /// 卡片分布（落卡判据可观测：reason / origin / source_grade）。
    pub fn card_distribution(&self, domain_id: &str, column: &str) -> Result<Vec<Bucket>, String> {
        const ALLOWED: [&str; 3] = ["reason", "origin", "source_grade"];
        if !ALLOWED.contains(&column) {
            return Err(format!("不支持的分布列: {column}（可选 {ALLOWED:?}）"));
        }
        let sql = format!(
            "SELECT {column}, COUNT(*) FROM card WHERE domain_id = ?1
             GROUP BY {column} ORDER BY COUNT(*) DESC, {column}"
        );
        let mut stmt = self
            .conn
            .prepare(&sql)
            .map_err(|e| format!("准备分布查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok(Bucket {
                    key: r.get(0)?,
                    count: r.get(1)?,
                })
            })
            .map_err(|e| format!("分布查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("分布读取失败: {e}"))
    }

    /// 回收站：已撤下的节点与卡片（可恢复，硬删除不在此层）。
    pub fn trash(&self, domain_id: &str) -> Result<Trash, String> {
        Ok(Trash {
            nodes: self.list_retired_nodes(domain_id)?,
            cards: self.list_retired_cards(domain_id)?,
        })
    }

    /// 已撤下的节点。
    pub fn list_retired_nodes(&self, domain_id: &str) -> Result<Vec<RetiredNode>, String> {
        self.query_rows(
            "SELECT id, label, retired_at, retire_reason FROM node
             WHERE domain_id = ?1 AND retired_at IS NOT NULL
             ORDER BY retired_at DESC",
            domain_id,
            "回收站节点",
            |r| {
                Ok(RetiredNode {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    retired_at: r.get(2)?,
                    retire_reason: r.get(3)?,
                })
            },
        )
    }

    /// 已撤下的卡片。
    pub fn list_retired_cards(&self, domain_id: &str) -> Result<Vec<RetiredCard>, String> {
        self.query_rows(
            "SELECT id, concept, retired_at, retire_reason FROM card
             WHERE domain_id = ?1 AND retired_at IS NOT NULL
             ORDER BY retired_at DESC",
            domain_id,
            "回收站卡片",
            |r| {
                Ok(RetiredCard {
                    id: r.get(0)?,
                    concept: r.get(1)?,
                    retired_at: r.get(2)?,
                    retire_reason: r.get(3)?,
                })
            },
        )
    }

    /// 一个领域的完整读侧快照（CLI `inspect` 与前端首屏共用同一形状）。
    pub fn snapshot(&self, domain_id: &str) -> Result<Snapshot, String> {
        let info = self.domain_info(domain_id)?;
        Ok(Snapshot {
            domain_id: domain_id.to_string(),
            domain_name: info.as_ref().map(|(n, _)| n.clone()),
            calibration_json: info.as_ref().map(|(_, c)| c.clone()),
            current_node_id: self.current_node_id(domain_id)?,
            overview: self.overview(domain_id)?,
            cards_by_reason: self.card_distribution(domain_id, "reason")?,
            nodes: self.list_nodes(domain_id)?,
            edges: self.list_edges(domain_id)?,
            sources: self.list_sources(domain_id)?,
            terms: self.list_terms(domain_id)?,
            cards: self.list_cards(domain_id)?,
            signals: self.list_signals(domain_id)?,
            path_entries: self.list_path_entries(domain_id)?,
        })
    }

    /// 行查询样板（prepare → query_map → collect）；单表列表共用。
    pub(super) fn query_rows<T, F>(
        &self,
        sql: &str,
        domain_id: &str,
        what: &str,
        map: F,
    ) -> Result<Vec<T>, String>
    where
        F: Fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    {
        let mut stmt = self
            .conn
            .prepare(sql)
            .map_err(|e| format!("准备{what}查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| map(r))
            .map_err(|e| format!("{what}查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{what}读取失败: {e}"))
    }
}
