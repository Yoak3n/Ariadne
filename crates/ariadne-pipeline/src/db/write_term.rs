//! 术语表落库：术语行（含别名 / 出处）+ 术语前置依赖（术语爆炸治理的存储侧）。

use std::collections::HashMap;

use rusqlite::{params, Connection};

use super::types::{FAMILIARITIES, MAX_ALIAS, MAX_DEFINITION};
use super::util::new_id;
use super::StateDb;
use crate::graph::{GraphSpec, TermSpec};

impl StateDb {
    /// 术语 + 术语前置依赖；返回前置依赖行数。
    pub(super) fn insert_terms(
        conn: &Connection,
        domain_id: &str,
        spec: &GraphSpec,
        row_ids: &HashMap<String, String>,
        source_rows: &HashMap<String, String>,
        now: &str,
    ) -> Result<usize, String> {
        let mut term_rows: HashMap<String, String> = HashMap::new();
        for t in &spec.terms {
            let row = Self::insert_term(conn, domain_id, t, row_ids, source_rows, now)?;
            Self::insert_aliases(conn, domain_id, &row, t, now)?;
            term_rows.entry(t.term.clone()).or_insert(row);
        }
        let mut count = 0;
        for t in &spec.terms {
            let Some(term_row) = term_rows.get(&t.term) else {
                continue;
            };
            for p in &t.prereqs {
                let Some(pre_row) = term_rows.get(p) else {
                    continue;
                };
                conn.execute(
                    "INSERT OR IGNORE INTO term_prereq (term_id, prereq_term_id)
                         VALUES (?1, ?2)",
                    params![term_row, pre_row],
                )
                .map_err(|e| format!("写 term_prereq 失败({}): {e}", t.term))?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// 单条术语；认识等级越界一律落回「没见过」，出处解析不到留 NULL。
    fn insert_term(
        conn: &Connection,
        domain_id: &str,
        t: &TermSpec,
        row_ids: &HashMap<String, String>,
        source_rows: &HashMap<String, String>,
        now: &str,
    ) -> Result<String, String> {
        let familiarity = if FAMILIARITIES.contains(&t.familiarity.as_str()) {
            t.familiarity.clone()
        } else {
            "没见过".to_string()
        };
        // 解释按长度上限截断而不是拒收：超一点不该让整块图谱落不了库
        let definition = t
            .definition
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| d.chars().take(MAX_DEFINITION).collect::<String>());
        let node_row = t.node.as_deref().and_then(|n| row_ids.get(n).cloned());
        let source_row = t
            .source
            .as_deref()
            .and_then(|s| source_rows.get(s).cloned());
        conn.execute(
            "INSERT OR IGNORE INTO term (id, domain_id, term, definition, familiarity,
                                            node_id, source_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                new_id("trm"),
                domain_id,
                t.term,
                definition,
                familiarity,
                node_row,
                source_row,
                now
            ],
        )
        .map_err(|e| format!("写 term 失败({}): {e}", t.term))?;
        // IGNORE 命中已有行时也要取回正确行 id（术语前置依赖按行 id 建链）
        conn.query_row(
            "SELECT id FROM term WHERE domain_id = ?1 AND term = ?2",
            params![domain_id, t.term],
            |r| r.get(0),
        )
        .map_err(|e| format!("取 term 行 id 失败({}): {e}", t.term))
    }

    /// 别名只做提及匹配：trim、去空、跳过与 canonical 相同的、按上限截断。
    fn insert_aliases(
        conn: &Connection,
        domain_id: &str,
        term_row: &str,
        t: &TermSpec,
        now: &str,
    ) -> Result<(), String> {
        for alias in &t.aliases {
            let alias = alias.trim();
            if alias.is_empty() || alias == t.term {
                continue;
            }
            let alias: String = alias.chars().take(MAX_ALIAS).collect();
            conn.execute(
                "INSERT OR IGNORE INTO term_alias (domain_id, term_id, alias, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![domain_id, term_row, alias, now],
            )
            .map_err(|e| format!("写 term_alias 失败({}): {e}", t.term))?;
        }
        Ok(())
    }
}
