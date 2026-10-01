//! SQLite 学习状态库：`docs/db-schema.sql` 是唯一 schema 来源（include_str! 引入）。
//!
//! 分层纪律：事实源 = SessionEvent JSONL；本库 = 投影 + 可查询元数据。
//! 删除 = retire；所有业务行带 domain_id；每跑一次 generate = 一个新 domain 行（历史不覆盖）。
//!
//! 覆盖面：schema 定稿的 11 张业务表全部接通——
//! domain / node / edge / source / node_source / term / term_prereq /
//! path_state / path_entry / behavior_signal / card。
//!
//! 职责划分：[`types`] 行类型与 IPC 形状 · [`util`] id/时间戳 · [`write`] 写侧 ·
//! [`read`] 读侧与聚合快照。

mod edit_card;
mod edit_node;
mod grade;
mod read;
mod read_card;
mod read_domain;
mod read_graph;
mod tree;
mod types;
mod util;
mod write;
mod write_graph;
mod write_path;
mod write_term;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_edit;

#[cfg(test)]
mod tests_fixture;

pub use edit_node::LIFECYCLES;
pub use grade::{best_source_grade, grade_from_evidence, SOURCE_PRIORITY, UNKNOWN};
pub use tree::MAX_DEPTH;
pub use types::{
    Bucket, CardRow, DomainRow, GraphInsert, NodeRow, Overview, PathEntryRow, RetiredCard,
    RetiredNode, SignalRow, Snapshot, SourceRow, TermRow, Trash, SIGNAL_KINDS,
};

use rusqlite::Connection;

/// schema（仓库根 docs/db-schema.sql）。
const SCHEMA: &str = include_str!("../../../../docs/db-schema.sql");

/// 学习状态库。
pub struct StateDb {
    conn: Connection,
}

impl StateDb {
    /// 打开（或创建）状态库并执行 schema。
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("打开状态库失败: {e}"))?;
        Self::init(conn)
    }

    /// 内存库（测试用）。
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("打开内存库失败: {e}"))?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, String> {
        let _: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
            .map_err(|e| format!("设置 WAL 失败: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| format!("开启外键失败: {e}"))?;
        conn.execute_batch(&idempotent_ddl())
            .map_err(|e| format!("建表失败: {e}"))?;
        Ok(Self { conn })
    }
}

/// 把 schema 的 DDL 变成幂等形式：同一个库要能反复打开（历史不覆盖，只补缺表）。
fn idempotent_ddl() -> String {
    SCHEMA
        .lines()
        .filter(|l| !l.trim_start().starts_with("PRAGMA"))
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with("CREATE TABLE ") {
                l.replacen("CREATE TABLE ", "CREATE TABLE IF NOT EXISTS ", 1)
            } else if t.starts_with("CREATE INDEX ") {
                l.replacen("CREATE INDEX ", "CREATE INDEX IF NOT EXISTS ", 1)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
