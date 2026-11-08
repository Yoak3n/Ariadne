//! 分章规格落库（P3）：按 (domain_id, node_id) **幂等 upsert**。
//!
//! 幂等是续跑安全的前提：重交同名规格即更新（不产生重复行、不覆盖历史位）。

use rusqlite::{params, Connection};

use super::util::{new_id, now_iso};
use super::StateDb;

/// 一条已通过校验、待落库的规格。
pub struct ChapterSpecInput {
    /// 对应节点行 id。
    pub node_id: String,
    /// 角色（章 / 节 / 条目）。
    pub role: String,
    /// 阅读序位置（0 起）。
    pub order_index: i64,
    /// 可验证的学习目标。
    pub objectives: Vec<String>,
    /// 讲什么。
    pub scope_in: Vec<String>,
    /// 不讲什么。
    pub scope_out: Vec<String>,
    /// 前置节点行 id（来自依赖边）。
    pub prereqs: Vec<String>,
    /// 术语名。
    pub terms: Vec<String>,
    /// 证据来源行 id。
    pub evidence_ids: Vec<String>,
    /// 篇幅预算（可省）。
    pub length_budget: Option<String>,
    /// 验收点。
    pub acceptance: Vec<String>,
    /// 状态（draft / ready）。
    pub status: String,
}

fn json_array(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_string())
}

impl StateDb {
    /// 幂等写入一条分章规格（同 `(domain_id, node_id)` 重交即更新）。
    pub fn upsert_chapter_spec(
        &self,
        domain_id: &str,
        spec: &ChapterSpecInput,
    ) -> Result<(), String> {
        Self::upsert_chapter_spec_on(&self.conn, domain_id, spec)
    }

    /// [`Self::upsert_chapter_spec`] 的连接版（课程修订事务里用）。
    pub(crate) fn upsert_chapter_spec_on(
        conn: &Connection,
        domain_id: &str,
        spec: &ChapterSpecInput,
    ) -> Result<(), String> {
        let now = now_iso();
        conn.execute(
            "INSERT INTO chapter_spec
                 (id, domain_id, node_id, role, order_index, objectives_json, scope_in_json,
                  scope_out_json, prereqs_json, terms_json, evidence_json, length_budget,
                  acceptance_json, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)
             ON CONFLICT (domain_id, node_id) DO UPDATE SET
                 role = excluded.role,
                 order_index = excluded.order_index,
                 objectives_json = excluded.objectives_json,
                 scope_in_json = excluded.scope_in_json,
                 scope_out_json = excluded.scope_out_json,
                 prereqs_json = excluded.prereqs_json,
                 terms_json = excluded.terms_json,
                 evidence_json = excluded.evidence_json,
                 length_budget = excluded.length_budget,
                 acceptance_json = excluded.acceptance_json,
                 status = excluded.status,
                 updated_at = excluded.updated_at",
            params![
                new_id("csp"),
                domain_id,
                spec.node_id,
                spec.role,
                spec.order_index,
                json_array(&spec.objectives),
                json_array(&spec.scope_in),
                json_array(&spec.scope_out),
                json_array(&spec.prereqs),
                json_array(&spec.terms),
                json_array(&spec.evidence_ids),
                spec.length_budget,
                json_array(&spec.acceptance),
                spec.status,
                now
            ],
        )
        .map_err(|e| format!("写 chapter_spec 失败（节点 {}）: {e}", spec.node_id))?;
        Ok(())
    }
}
