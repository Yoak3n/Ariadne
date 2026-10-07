//! 路径落库：当前位置（`path_state`）与过程记录（`path_entry`：岔路 / 待补）。
//!
//! 两条写入路径：生成期由 build 块的 `path_entries` 批量落（`insert_path_entries`），
//! 运行期由用户/agent 逐条增删（[`StateDb::add_path_entry`] / [`StateDb::resolve_path_entry`]）。

use std::collections::HashMap;

use rusqlite::params;

use super::util::{new_id, now_iso};
use super::StateDb;
use crate::graph::{GraphSpec, PATH_ENTRY_KINDS};

impl StateDb {
    /// 路径状态：当前位置 = path 首节点（若可解析）。
    pub(super) fn upsert_path_state(
        &self,
        domain_id: &str,
        spec: &GraphSpec,
        row_ids: &HashMap<String, String>,
        now: &str,
    ) -> Result<(), String> {
        let current = spec.path.first().and_then(|p| row_ids.get(p).cloned());
        self.conn
            .execute(
                "INSERT INTO path_state (domain_id, current_node_id, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(domain_id) DO UPDATE SET current_node_id = ?2, updated_at = ?3",
                params![domain_id, current, now],
            )
            .map_err(|e| format!("写 path_state 失败: {e}"))?;
        Ok(())
    }

    /// 生成期批量落路径过程记录（岔路 / 待补节点）。
    pub(super) fn insert_path_entries(
        &self,
        domain_id: &str,
        spec: &GraphSpec,
        row_ids: &HashMap<String, String>,
        now: &str,
    ) -> Result<usize, String> {
        let mut count = 0;
        for entry in &spec.path_entries {
            let node_row = entry.node.as_deref().and_then(|n| row_ids.get(n).cloned());
            self.conn
                .execute(
                    "INSERT INTO path_entry (id, domain_id, kind, node_id, branch_ref, note,
                                             resolved_at, created_at)
                     VALUES (?1, ?2, ?3, ?4, NULL, ?5, NULL, ?6)",
                    params![
                        new_id("pth"),
                        domain_id,
                        entry.kind,
                        node_row,
                        entry.note,
                        now
                    ],
                )
                .map_err(|e| format!("写 path_entry 失败: {e}"))?;
            count += 1;
        }
        Ok(count)
    }

    /// 运行期新增一条路径过程记录（岔路 / 待补）；返回行 id。
    ///
    /// 门槛在工具层：`kind` 必须在词表内，`node_id` 必须属于本领域
    /// （否则跨领域的 node_id 会把两个领域的数据串起来）。
    pub fn add_path_entry(
        &self,
        domain_id: &str,
        kind: &str,
        node_id: Option<&str>,
        note: &str,
    ) -> Result<String, String> {
        if !PATH_ENTRY_KINDS.contains(&kind) {
            return Err(format!(
                "路径记录类型非法: {kind}（词表 {PATH_ENTRY_KINDS:?}）"
            ));
        }
        if let Some(node) = node_id {
            let owned: bool = self
                .conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM node WHERE id = ?1 AND domain_id = ?2)",
                    params![node, domain_id],
                    |r| r.get(0),
                )
                .map_err(|e| format!("校验节点归属失败: {e}"))?;
            if !owned {
                return Err(format!("节点 {node} 不属于本领域"));
            }
        }
        let id = new_id("pth");
        self.conn
            .execute(
                "INSERT INTO path_entry (id, domain_id, kind, node_id, branch_ref, note,
                                         resolved_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5, NULL, ?6)",
                params![id, domain_id, kind, node_id, note, now_iso()],
            )
            .map_err(|e| format!("写 path_entry 失败: {e}"))?;
        Ok(id)
    }

    /// 标记路径记录已解决（幂等）；返回是否命中一条未解决记录。
    pub fn resolve_path_entry(&self, entry_id: &str) -> Result<bool, String> {
        let n = self
            .conn
            .execute(
                "UPDATE path_entry SET resolved_at = ?1 WHERE id = ?2 AND resolved_at IS NULL",
                params![now_iso(), entry_id],
            )
            .map_err(|e| format!("更新 path_entry 失败: {e}"))?;
        Ok(n > 0)
    }
}
