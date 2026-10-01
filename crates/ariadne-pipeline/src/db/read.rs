//! 读侧：概览、分布、列表，以及 CLI 与前端共用的领域快照。

use rusqlite::params;

use super::types::{
    Bucket, CardRow, DomainRow, NodeRow, Overview, PathEntryRow, SignalRow, Snapshot, SourceRow,
    TermRow,
};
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

    /// 节点列表（按深度、标签排序 = 呈现树序）。
    pub fn list_nodes(&self, domain_id: &str) -> Result<Vec<NodeRow>, String> {
        self.query_rows(
            "SELECT id, label, parent_id, depth, scope, lifecycle, evidence_grade
             FROM node WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY depth, label",
            domain_id,
            "节点",
            |r| {
                Ok(NodeRow {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    parent_id: r.get(2)?,
                    depth: r.get(3)?,
                    scope: r.get(4)?,
                    lifecycle: r.get(5)?,
                    evidence_grade: r.get(6)?,
                })
            },
        )
    }

    /// 来源列表（回溯入口）。
    pub fn list_sources(&self, domain_id: &str) -> Result<Vec<SourceRow>, String> {
        self.query_rows(
            "SELECT id, grade, title, url, fingerprint, imported_by
             FROM source WHERE domain_id = ?1 ORDER BY grade, title",
            domain_id,
            "来源",
            |r| {
                Ok(SourceRow {
                    id: r.get(0)?,
                    grade: r.get(1)?,
                    title: r.get(2)?,
                    url: r.get(3)?,
                    fingerprint: r.get(4)?,
                    imported_by: r.get(5)?,
                })
            },
        )
    }

    /// 术语列表（认识等级 / 挂图位置 / 出处）。
    pub fn list_terms(&self, domain_id: &str) -> Result<Vec<TermRow>, String> {
        self.query_rows(
            "SELECT id, term, familiarity, node_id, source_id
             FROM term WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY familiarity, term",
            domain_id,
            "术语",
            |r| {
                Ok(TermRow {
                    id: r.get(0)?,
                    term: r.get(1)?,
                    familiarity: r.get(2)?,
                    node_id: r.get(3)?,
                    source_id: r.get(4)?,
                })
            },
        )
    }

    /// 路径过程记录（岔路 / 待补；未解决的排前面）。
    pub fn list_path_entries(&self, domain_id: &str) -> Result<Vec<PathEntryRow>, String> {
        self.query_rows(
            "SELECT id, kind, node_id, note, resolved_at, created_at
             FROM path_entry WHERE domain_id = ?1
             ORDER BY (resolved_at IS NOT NULL), created_at DESC",
            domain_id,
            "路径记录",
            |r| {
                Ok(PathEntryRow {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    node_id: r.get(2)?,
                    note: r.get(3)?,
                    resolved_at: r.get(4)?,
                    created_at: r.get(5)?,
                })
            },
        )
    }

    /// 卡片列表（读侧投影）。
    pub fn list_cards(&self, domain_id: &str) -> Result<Vec<CardRow>, String> {
        self.query_rows(
            "SELECT concept, one_line, anchor_node_id, source_grade, reason, origin,
                    doubt_flag, creator_role, creator_turn
             FROM card WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY reason, concept",
            domain_id,
            "卡片",
            |r| {
                Ok(CardRow {
                    concept: r.get(0)?,
                    one_line: r.get(1)?,
                    anchor_node_id: r.get(2)?,
                    source_grade: r.get(3)?,
                    reason: r.get(4)?,
                    origin: r.get(5)?,
                    doubt_flag: r.get(6)?,
                    creator_role: r.get(7)?,
                    creator_turn: r.get(8)?,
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

    /// 全部领域（按创建时间倒序；领域选择器用）。
    pub fn list_domains(&self) -> Result<Vec<DomainRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, calibration_json, created_at FROM domain
                 ORDER BY created_at DESC, id DESC",
            )
            .map_err(|e| format!("准备领域列表失败: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DomainRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    calibration_json: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| format!("领域列表查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("领域列表读取失败: {e}"))
    }

    /// 最近一次登记领域的行 id。
    pub fn latest_domain_id(&self) -> Result<Option<String>, String> {
        self.scalar_domain("SELECT id FROM domain ORDER BY created_at DESC, id DESC LIMIT 1", None)
    }

    /// 按领域名查最近一次登记的行 id（同名多跑时取最新）。
    pub fn find_domain_id(&self, name: &str) -> Result<Option<String>, String> {
        self.scalar_domain(
            "SELECT id FROM domain WHERE name = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
            Some(name),
        )
    }

    /// 领域名 → 行 id；`name` 为 None 时取最近一次登记的领域。
    pub fn resolve_domain_id(&self, name: Option<&str>) -> Result<Option<String>, String> {
        match name {
            Some(n) => self.find_domain_id(n),
            None => self.latest_domain_id(),
        }
    }

    /// 领域名 + 校准 JSON（报告用）。
    pub fn domain_info(&self, domain_id: &str) -> Result<Option<(String, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, calibration_json FROM domain WHERE id = ?1")
            .map_err(|e| format!("准备领域查询失败: {e}"))?;
        let mut rows = stmt
            .query(params![domain_id])
            .map_err(|e| format!("领域查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("领域读取失败: {e}"))? {
            Some(r) => Ok(Some((
                r.get(0).map_err(|e| format!("领域列读取失败: {e}"))?,
                r.get(1).map_err(|e| format!("校准列读取失败: {e}"))?,
            ))),
            None => Ok(None),
        }
    }

    /// 一个领域的完整读侧快照（CLI `inspect` 与前端首屏共用同一形状）。
    pub fn snapshot(&self, domain_id: &str) -> Result<Snapshot, String> {
        let info = self.domain_info(domain_id)?;
        Ok(Snapshot {
            domain_id: domain_id.to_string(),
            domain_name: info.as_ref().map(|(n, _)| n.clone()),
            calibration_json: info.as_ref().map(|(_, c)| c.clone()),
            overview: self.overview(domain_id)?,
            cards_by_reason: self.card_distribution(domain_id, "reason")?,
            nodes: self.list_nodes(domain_id)?,
            sources: self.list_sources(domain_id)?,
            terms: self.list_terms(domain_id)?,
            cards: self.list_cards(domain_id)?,
            signals: self.list_signals(domain_id)?,
            path_entries: self.list_path_entries(domain_id)?,
        })
    }

    /// 单值查询（领域 id 解析共用）。
    fn scalar_domain(&self, sql: &str, name: Option<&str>) -> Result<Option<String>, String> {
        let mut stmt = self
            .conn
            .prepare(sql)
            .map_err(|e| format!("准备领域查询失败: {e}"))?;
        let mut rows = match name {
            Some(n) => stmt.query(params![n]),
            None => stmt.query([]),
        }
        .map_err(|e| format!("领域查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("领域读取失败: {e}"))? {
            Some(r) => Ok(Some(r.get(0).map_err(|e| format!("领域列读取失败: {e}"))?)),
            None => Ok(None),
        }
    }

    /// 行查询样板（prepare → query_map → collect）。
    fn query_rows<T, F>(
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
