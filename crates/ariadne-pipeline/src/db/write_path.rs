//! 路径落库：当前位置（`path_state`）与过程记录（`path_entry`：岔路 / 待补）。

use std::collections::HashMap;

use rusqlite::params;

use super::util::new_id;
use super::StateDb;
use crate::graph::GraphSpec;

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

    /// 路径过程记录（岔路 / 待补节点）。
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
                    params![new_id("pth"), domain_id, entry.kind, node_row, entry.note, now],
                )
                .map_err(|e| format!("写 path_entry 失败: {e}"))?;
            count += 1;
        }
        Ok(count)
    }
}
