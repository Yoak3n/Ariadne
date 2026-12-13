//! 库句柄：[`StateDb`] 与它的生命周期（打开 / 建 schema / 补列）。
//!
//! 从 `mod.rs` 搬出来：`mod.rs` 只做声明与 re-export（AGENTS.md），
//! 而「连接怎么开、schema 怎么建」是业务，不该住在模块根。

use rusqlite::Connection;

use super::schema;

/// 学习状态库。
pub struct StateDb {
    /// 连接：`db/` 各读写文件经 [`conn`] 取用，字段本身不出本模块。
    conn: Connection,
}

/// 库内读写用的连接。
///
/// `pub` 只到 `db/` 这一层：`state` 是私有子模块、不在 `db/mod.rs` 里 re-export，
/// 所以 crate 外拿不到；`StateDb` 本身对外可见，字段不能直接 `pub`。
pub fn conn(db: &StateDb) -> &Connection {
    &db.conn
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
        schema::init_conn(&conn)?;
        Ok(Self { conn })
    }
}

/// 开一个事务（课程修订等多步写的原子边界；调用方 commit / drop 回滚）。
///
/// 自由函数而不是 `StateDb` 方法：连接级动作由 [`super`] 统一 re-export 给
/// 事务里的调用方（`research::revise`），关联函数没法用 `use` 收口。
pub fn transaction(db: &StateDb) -> Result<rusqlite::Transaction<'_>, String> {
    db.conn
        .unchecked_transaction()
        .map_err(|e| format!("开启事务失败: {e}"))
}
