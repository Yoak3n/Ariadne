//! 学习状态库**读侧**：打开库、领域列表、聚合快照、回收站。
//!
//! 只做「打开库 + 取投影」，不碰 Tauri——所以能直接 `cargo test`。
//! 聚合口径复用管线 crate 的 `StateDb::snapshot`，与 CLI `inspect` 同源，避免两端漂移。
//! 写侧在 [`super::learning_edit`]。

use std::path::Path;

use ariadne_pipeline::db::{DomainRow, Snapshot, StateDb, Trash};

/// 打开状态库；库不存在时**自动建库**（首次打开桌面端不该被 CLI 挡住）。
///
/// `StateDb::open` 会跑建表与补列；这里只补一件事：父目录不存在时先建出来
/// （SQLite 会建文件，但不会建目录）。
pub fn open(path: &Path) -> Result<StateDb, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建状态库目录 {} 失败: {e}", parent.display()))?;
        }
    }
    StateDb::open(path)
}

/// 解析领域行 id；`domain` 为 None 时取最近一次登记的领域。
pub(crate) fn resolve_domain_row(db: &StateDb, domain: Option<&str>) -> Result<String, String> {
    db.resolve_domain_id(domain)?.ok_or_else(|| match domain {
        Some(name) => format!("库中没有领域「{name}」"),
        None => "库中还没有任何领域".to_string(),
    })
}

/// 全部领域（按创建时间倒序）。
pub fn domains(path: &Path) -> Result<Vec<DomainRow>, String> {
    open(path)?.list_domains()
}

/// 一个领域的完整快照；`domain` 为 None 时取最近一次登记的领域。
pub fn snapshot(path: &Path, domain: Option<&str>) -> Result<Snapshot, String> {
    let db = open(path)?;
    let id = resolve_domain_row(&db, domain)?;
    db.snapshot(&id)
}

/// 回收站：已撤下的节点与卡片（可恢复）。
pub fn trash(path: &Path, domain: Option<&str>) -> Result<Trash, String> {
    let db = open(path)?;
    let id = resolve_domain_row(&db, domain)?;
    db.trash(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_db_is_created_and_empty() {
        let dir = std::env::temp_dir().join(format!(
            "ariadne-core-create-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("state.db");
        let db = open(&path).expect("首次打开应自动建库");
        assert!(path.exists(), "库文件应当被创建");
        assert!(db.list_domains().unwrap().is_empty(), "新库没有领域");
        assert!(snapshot(&path, None).unwrap_err().contains("没有任何领域"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_domains_and_reads_snapshot_by_name() {
        let dir = std::env::temp_dir().join(format!("ariadne-core-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        {
            let db = StateDb::open(&path).unwrap();
            db.ensure_domain("Python").unwrap();
        }

        let domains = domains(&path).unwrap();
        assert_eq!(domains.len(), 1);
        assert_eq!(domains[0].name, "Python");

        let snap = snapshot(&path, Some("Python")).unwrap();
        assert_eq!(snap.domain_name.as_deref(), Some("Python"));
        assert_eq!(snap.overview.domain, 1);
        assert!(trash(&path, None).unwrap().nodes.is_empty());

        assert!(snapshot(&path, Some("Rust"))
            .unwrap_err()
            .contains("没有领域"));
        assert!(snapshot(&path, None).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
