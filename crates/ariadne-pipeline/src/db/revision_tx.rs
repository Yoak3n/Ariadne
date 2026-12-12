//! 课程修订 / 重开课程的行级写入（事务版）。
//!
//! 只放「现有 `edit_node` / `write_graph` 没有的可复用动作」：
//! 解析节点、插入节点 / 边、重置学习状态、找阅读序第一节。
//! 图结构校验不在这里——修订的应用层会拿整张图跑 `graph::validate`。

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};

use super::util::{new_id, normalize_note, now_iso};
use super::StateDb;

impl StateDb {
    /// 按节点名或行 id 解析一个未撤下的节点；找不到就报错。
    pub(crate) fn resolve_node_on(
        conn: &Connection,
        domain_id: &str,
        key: &str,
    ) -> Result<String, String> {
        conn.query_row(
            "SELECT id FROM node
             WHERE domain_id = ?1 AND retired_at IS NULL AND (label = ?2 OR id = ?2)
             LIMIT 1",
            params![domain_id, key],
            |r| r.get(0),
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => {
                format!("图上没有节点「{key}」（用节点名或 id）")
            }
            other => format!("查节点「{key}」失败: {other}"),
        })
    }

    /// 节点深度（新节点算深度用）。
    pub(crate) fn node_depth_on(conn: &Connection, node_id: &str) -> Result<i64, String> {
        conn.query_row(
            "SELECT depth FROM node WHERE id = ?1 AND retired_at IS NULL",
            params![node_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("查节点深度失败: {e}"))
    }

    /// 插入一个新节点（`sort_index` 留给应用层按位置实体化）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn insert_node_on(
        conn: &Connection,
        domain_id: &str,
        label: &str,
        summary: Option<&str>,
        parent_id: Option<&str>,
        depth: i64,
        evidence: &str,
        created_by: &str,
    ) -> Result<String, String> {
        let id = new_id("nod");
        let now = now_iso();
        conn.execute(
            "INSERT INTO node
                 (id, domain_id, label, summary, parent_id, depth, scope, lifecycle,
                  evidence_grade, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '全景', '待补', ?7, ?8, ?9, ?9)",
            params![id, domain_id, label, summary, parent_id, depth, evidence, created_by, now],
        )
        .map_err(|e| format!("加节点「{label}」失败: {e}"))?;
        Ok(id)
    }

    /// 插入一条依赖边；已存在（同 domain/pre/suc/kind）时返回 `false`。
    ///
    /// 已存在且当前 note 为空时，允许用这次修订的 reason 补写（不复活已撤下的边）。
    pub(crate) fn insert_edge_on(
        conn: &Connection,
        domain_id: &str,
        pre_id: &str,
        suc_id: &str,
        kind: &str,
        note: Option<&str>,
        created_by: &str,
    ) -> Result<bool, String> {
        let note = normalize_note(note);
        let inserted = conn
            .execute(
                "INSERT OR IGNORE INTO edge
                     (id, domain_id, pre_id, suc_id, kind, note, created_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    new_id("edg"),
                    domain_id,
                    pre_id,
                    suc_id,
                    kind,
                    note.clone(),
                    created_by,
                    now_iso()
                ],
            )
            .map_err(|e| format!("加边失败: {e}"))?;
        if inserted == 0 {
            if let Some(note) = note {
                conn.execute(
                    "UPDATE edge SET note = ?1
                     WHERE domain_id = ?2 AND pre_id = ?3 AND suc_id = ?4 AND kind = ?5
                       AND retired_at IS NULL AND (note IS NULL OR TRIM(note) = '')",
                    params![note, domain_id, pre_id, suc_id, kind],
                )
                .map_err(|e| format!("补写边解释失败: {e}"))?;
            }
        }
        Ok(inserted > 0)
    }

    /// 位置起点：图谱里第一章（depth ≥ 2；课表按节推进见 [`super::syllabus`]）。
    pub(crate) fn first_section_on(
        conn: &Connection,
        domain_id: &str,
    ) -> Result<Option<String>, String> {
        conn.query_row(
            "SELECT id FROM node
             WHERE domain_id = ?1 AND retired_at IS NULL AND depth >= 2
             ORDER BY sort_index IS NULL, sort_index, created_at, id
             LIMIT 1",
            params![domain_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("找第一节失败: {e}"))
    }

    /// 所有未撤下节点的「一句话概述」（修订摘要用；`NodeRow` 读侧不带 summary）。
    pub(crate) fn node_summaries(
        &self,
        domain_id: &str,
    ) -> Result<HashMap<String, String>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, summary FROM node
                 WHERE domain_id = ?1 AND retired_at IS NULL AND summary IS NOT NULL",
            )
            .map_err(|e| format!("准备节点概述查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| format!("节点概述查询失败: {e}"))?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, summary) = row.map_err(|e| format!("节点概述读取失败: {e}"))?;
            out.insert(id, summary);
        }
        Ok(out)
    }

    /// 把当前位置清空（重开课程但图上没有可讲的节时）。
    pub(crate) fn clear_current_node_on(conn: &Connection, domain_id: &str) -> Result<(), String> {
        conn.execute(
            "UPDATE path_state SET current_node_id = NULL, updated_at = ?1 WHERE domain_id = ?2",
            params![now_iso(), domain_id],
        )
        .map_err(|e| format!("清当前位置失败: {e}"))?;
        Ok(())
    }

    /// 把所有未撤下节点的生命周期重置为 `待补`；返回节点数。
    pub(crate) fn reset_lifecycles_on(conn: &Connection, domain_id: &str) -> Result<usize, String> {
        conn.execute(
            "UPDATE node SET lifecycle = '待补', updated_at = ?1
             WHERE domain_id = ?2 AND retired_at IS NULL",
            params![now_iso(), domain_id],
        )
        .map_err(|e| format!("重置学习状态失败: {e}"))
    }
}
