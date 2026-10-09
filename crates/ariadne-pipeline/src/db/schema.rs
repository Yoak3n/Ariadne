//! schema 的加载与**建库幂等化**：`docs/db-schema.sql` 是唯一 schema 来源。
//!
//! 这一层只关心「怎么把一份 DDL 安全地apply到任意一个新库/老库」，
//! 不管业务读写（那在 `write*` / `read*`）。
//!
//! ⚠️ 现在只有「补列」这一种演进手段（[`ADDED_COLUMNS`]）。真要改列 / 加索引时，
//! 应当升级成带版本号的迁移目录（见 docs/code-organization.md 的 A4）。

use rusqlite::Connection;

/// schema（仓库根 docs/db-schema.sql）。
pub(crate) const SCHEMA: &str = include_str!("../../../../docs/db-schema.sql");

/// schema 定稿后又加的列（表名, 列名, 补列 DDL）。
///
/// `CREATE TABLE IF NOT EXISTS` 对**已存在**的表什么都不做，所以老库不会自动长出新列——
/// 加列必须在这里显式补，否则老库一 `SELECT` 新列就炸。
const ADDED_COLUMNS: [(&str, &str, &str); 5] = [
    (
        "term",
        "definition",
        "ALTER TABLE term ADD COLUMN definition TEXT",
    ),
    (
        "node",
        "sort_index",
        "ALTER TABLE node ADD COLUMN sort_index INTEGER",
    ),
    (
        "source",
        "fetched_at",
        "ALTER TABLE source ADD COLUMN fetched_at TEXT",
    ),
    (
        "source",
        "content_hash",
        "ALTER TABLE source ADD COLUMN content_hash TEXT",
    ),
    (
        "source",
        "snippet",
        "ALTER TABLE source ADD COLUMN snippet TEXT",
    ),
];

/// 初始化一个连接：WAL + 外键 + 建表（幂等）+ 补列。
pub(crate) fn init_conn(conn: &Connection) -> Result<(), String> {
    let _: String = conn
        .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
        .map_err(|e| format!("设置 WAL 失败: {e}"))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| format!("开启外键失败: {e}"))?;
    conn.execute_batch(&idempotent_ddl())
        .map_err(|e| format!("建表失败: {e}"))?;
    ensure_columns(conn)?;
    Ok(())
}

/// 给老库补上后加的列（新库由 DDL 直接带上，这里查一遍是空操作）。
fn ensure_columns(conn: &Connection) -> Result<(), String> {
    for (table, column, ddl) in ADDED_COLUMNS {
        if !has_column(conn, table, column)? {
            conn.execute(ddl, [])
                .map_err(|e| format!("补列 {table}.{column} 失败: {e}"))?;
        }
    }
    Ok(())
}

/// 表里是否已有该列（`PRAGMA table_info` 的第 2 列是列名）。
fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| format!("读表结构失败（{table}）: {e}"))?;
    let mut rows = stmt
        .query([])
        .map_err(|e| format!("读表结构失败（{table}）: {e}"))?;
    while let Some(row) = rows
        .next()
        .map_err(|e| format!("读表结构失败（{table}）: {e}"))?
    {
        let name: String = row.get(1).map_err(|e| format!("读列名失败: {e}"))?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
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
