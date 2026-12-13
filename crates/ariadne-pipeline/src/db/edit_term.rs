//! 术语**运行期**编辑：随聊登记新术语、更新认识等级与一句话解释。
//!
//! 与 build 阶段的 `insert_terms`（写侧一次性落图）不同：这里是线②交流线在跑的过程中
//! 改术语表（设计 5.7「术语表随聊更新」）。门槛在工具层，本层只保证：
//! 等级必须在词表内（schema 的 CHECK 是最后一道）、术语名归一化后非空。

use rusqlite::params;

use super::types::FAMILIARITIES;
use super::util::{new_id, now_iso};
use super::StateDb;

/// 登记/更新一条术语的结果（工具层据此回话）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermUpsert {
    /// 是否新建（false = 更新既有）。
    pub created: bool,
    /// 更新前的认识等级（新建时为 `None`）。
    pub previous: Option<String>,
    /// 落库后的认识等级。
    pub familiarity: String,
}

impl StateDb {
    /// 登记或更新一条术语（按 `domain_id + term` 唯一键 upsert）。
    ///
    /// `definition` 为 `None` 时**不动**已有解释（升级等级不该把解释抹掉）；
    /// 传 `Some` 则覆盖。
    ///
    /// 返回 `Err` 的两种情形：等级不在 [`FAMILIARITIES`] 内、术语名为空。
    pub fn upsert_term(
        &self,
        domain_id: &str,
        term: &str,
        familiarity: &str,
        definition: Option<&str>,
    ) -> Result<TermUpsert, String> {
        let term = term.trim();
        if term.is_empty() {
            return Err("术语名不能为空".into());
        }
        if !FAMILIARITIES.contains(&familiarity) {
            return Err(format!(
                "认识等级非法: {familiarity}（词表 {FAMILIARITIES:?}）"
            ));
        }
        let existing: Option<String> = super::state::conn(self)
            .query_row(
                "SELECT familiarity FROM term WHERE domain_id = ?1 AND term = ?2",
                params![domain_id, term],
                |r| r.get(0),
            )
            .ok();

        match existing {
            Some(previous) => {
                super::state::conn(self)
                    .execute(
                        "UPDATE term SET familiarity = ?3,
                                         definition = COALESCE(?4, definition),
                                         updated_at = ?5
                         WHERE domain_id = ?1 AND term = ?2",
                        params![domain_id, term, familiarity, definition, now_iso()],
                    )
                    .map_err(|e| format!("更新术语失败({term}): {e}"))?;
                Ok(TermUpsert {
                    created: false,
                    previous: Some(previous),
                    familiarity: familiarity.to_string(),
                })
            }
            None => {
                super::state::conn(self)
                    .execute(
                        "INSERT INTO term (id, domain_id, term, definition, familiarity,
                                           created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                        params![
                            new_id("trm"),
                            domain_id,
                            term,
                            definition,
                            familiarity,
                            now_iso()
                        ],
                    )
                    .map_err(|e| format!("登记术语失败({term}): {e}"))?;
                Ok(TermUpsert {
                    created: true,
                    previous: None,
                    familiarity: familiarity.to_string(),
                })
            }
        }
    }
}
