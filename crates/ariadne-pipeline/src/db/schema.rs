//! schema 的加载与**建库幂等化**：`docs/db-schema.sql` 是唯一 schema 来源。
//!
//! 这一层只关心「怎么把一份 DDL 安全地apply到任意一个新库/老库」，
//! 不管业务读写（那在 `write*` / `read*`）。
//!
//! ⚠️ 演进手段只有三种：**补列**（[`ADDED_COLUMNS`]）、**删列**（[`DROPPED_COLUMNS`]）
//! 与**建约束前修数据**（[`retire_duplicate_active_cards`] 之于活跃唯一索引）。
//! 再要改列类型 / 改 CHECK 时，应当升级成带版本号的迁移目录
//! （见 docs/code-organization.md 的 A4）。

use std::collections::HashMap;

use rusqlite::Connection;

/// schema（仓库根 docs/db-schema.sql）。
pub(crate) const SCHEMA: &str = include_str!("../../../../docs/db-schema.sql");

/// schema 定稿后又加的列（表名, 列名, 补列 DDL）。
///
/// `CREATE TABLE IF NOT EXISTS` 对**已存在**的表什么都不做，所以老库不会自动长出新列——
/// 加列必须在这里显式补，否则老库一 `SELECT` 新列就炸。
const ADDED_COLUMNS: [(&str, &str, &str); 10] = [
    (
        "domain",
        "title",
        "ALTER TABLE domain ADD COLUMN title TEXT",
    ),
    (
        "domain",
        "course_dir",
        "ALTER TABLE domain ADD COLUMN course_dir TEXT",
    ),
    (
        "card",
        "creator_branch",
        "ALTER TABLE card ADD COLUMN creator_branch TEXT",
    ),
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
    ("source", "path", "ALTER TABLE source ADD COLUMN path TEXT"),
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
    ("edge", "note", "ALTER TABLE edge ADD COLUMN note TEXT"),
];

/// schema 定稿后删掉的列（表名, 列名）——老库把列丢掉，与新库对齐。
///
/// `domain.calibration_json`（导读校准三问：用途 / 基础 / 预算）是用户定的：
/// 项目不需要这三个字段，列与数据一并清掉。
const DROPPED_COLUMNS: [(&str, &str); 1] = [("domain", "calibration_json")];

/// 初始化一个连接：WAL + 外键 + **建约束前修数据** + 建表（幂等）+ 补列 / 删列。
pub(crate) fn init_conn(conn: &Connection) -> Result<(), String> {
    let _: String = conn
        .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
        .map_err(|e| format!("设置 WAL 失败: {e}"))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| format!("开启外键失败: {e}"))?;
    // 修数据必须在建索引之前：唯一索引建在脏数据上会直接失败，老库一开就炸。
    retire_duplicate_active_cards(conn)?;
    conn.execute_batch(&idempotent_ddl())
        .map_err(|e| format!("建表失败: {e}"))?;
    ensure_columns(conn)?;
    drop_columns(conn)?;
    Ok(())
}

/// 建活跃唯一索引之前，把老库里的「同域同概念活跃重复卡」退役。
///
/// 保留同概念里**最早的一张**（`created_at` 序，同刻按 id），其余按 retire 处理：
/// 回收站可恢复、理由写清与哪张重复（ADR-0005：删除一律是 retire，没有硬删除）。
/// 新库走空操作（`card` 表都还没建）。
fn retire_duplicate_active_cards(conn: &Connection) -> Result<(), String> {
    if !has_table(conn, "card")? {
        return Ok(());
    }
    let mut stmt = conn
        .prepare(
            "SELECT id, domain_id, concept FROM card
             WHERE retired_at IS NULL
               AND (domain_id, concept) IN (
                 SELECT domain_id, concept FROM card WHERE retired_at IS NULL
                 GROUP BY domain_id, concept HAVING COUNT(*) > 1
               )
             ORDER BY domain_id, concept, created_at, id",
        )
        .map_err(|e| format!("查重复卡片失败: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("查重复卡片失败: {e}"))?;

    // 组键是 (domain_id, concept)：第一个见到的保留，其余退役。
    let mut kept: HashMap<String, String> = HashMap::new();
    let mut duplicates: Vec<(String, String)> = Vec::new();
    for row in rows {
        let (id, domain, concept) = row.map_err(|e| format!("读重复卡片失败: {e}"))?;
        match kept.entry(format!("{domain}\u{1}{concept}")) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(id);
            }
            std::collections::hash_map::Entry::Occupied(slot) => {
                duplicates.push((id, slot.get().clone()));
            }
        }
    }
    if duplicates.is_empty() {
        return Ok(());
    }
    let now = super::util::now_iso();
    for (id, kept_id) in duplicates {
        conn.execute(
            "UPDATE card SET retired_at = ?1, retire_reason = ?2, updated_at = ?1
             WHERE id = ?3 AND retired_at IS NULL",
            rusqlite::params![
                now,
                format!("迁移去重：与 {kept_id} 同概念（保留最早一张）"),
                id
            ],
        )
        .map_err(|e| format!("退役重复卡片失败（{id}）: {e}"))?;
    }
    Ok(())
}

/// 表是否已存在（老库 / 新库的分岔点）。
fn has_table(conn: &Connection, table: &str) -> Result<bool, String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get(0),
        )
        .map_err(|e| format!("读表清单失败（{table}）: {e}"))?;
    Ok(count > 0)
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

/// 给老库删掉不再要的列（新库的 DDL 里本来就没有，这里是空操作）。
fn drop_columns(conn: &Connection) -> Result<(), String> {
    for (table, column) in DROPPED_COLUMNS {
        if has_column(conn, table, column)? {
            conn.execute(&format!("ALTER TABLE {table} DROP COLUMN {column}"), [])
                .map_err(|e| format!("删列 {table}.{column} 失败: {e}"))?;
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
            } else if t.starts_with("CREATE UNIQUE INDEX ") {
                l.replacen(
                    "CREATE UNIQUE INDEX ",
                    "CREATE UNIQUE INDEX IF NOT EXISTS ",
                    1,
                )
            } else if t.starts_with("CREATE INDEX ") {
                l.replacen("CREATE INDEX ", "CREATE INDEX IF NOT EXISTS ", 1)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
