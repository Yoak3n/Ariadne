//! 分章规格读侧：清单与覆盖检查（P3）。

use rusqlite::params;

use super::types::ChapterSpecRow;
use super::StateDb;

fn parse_array(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

impl StateDb {
    /// 领域全部分章规格（按阅读序 `order_index`）。
    pub fn list_chapter_specs(&self, domain_id: &str) -> Result<Vec<ChapterSpecRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, node_id, role, order_index, objectives_json, scope_in_json,
                        scope_out_json, prereqs_json, terms_json, evidence_json, length_budget,
                        acceptance_json, status
                 FROM chapter_spec WHERE domain_id = ?1 ORDER BY order_index, id",
            )
            .map_err(|e| format!("准备分章规格查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok(ChapterSpecRow {
                    id: r.get(0)?,
                    node_id: r.get(1)?,
                    role: r.get(2)?,
                    order_index: r.get(3)?,
                    objectives: parse_array(&r.get::<_, String>(4)?),
                    scope_in: parse_array(&r.get::<_, String>(5)?),
                    scope_out: parse_array(&r.get::<_, String>(6)?),
                    prereqs: parse_array(&r.get::<_, String>(7)?),
                    terms: parse_array(&r.get::<_, String>(8)?),
                    evidence_ids: parse_array(&r.get::<_, String>(9)?),
                    length_budget: r.get(10)?,
                    acceptance: parse_array(&r.get::<_, String>(11)?),
                    status: r.get(12)?,
                })
            })
            .map_err(|e| format!("分章规格查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("分章规格读取失败: {e}"))
    }
}
