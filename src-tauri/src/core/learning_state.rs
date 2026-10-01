//! 学习状态库读写：领域列表、聚合快照，以及运行期的路径记录增改。
//!
//! 只做「打开库 + 读写投影」，不碰 Tauri——所以能直接 `cargo test`。
//! 聚合口径复用管线 crate 的 `StateDb::snapshot`，与 CLI `inspect` 同源，避免两端漂移。

use std::path::Path;

use ariadne_pipeline::db::{DomainRow, Snapshot, StateDb};

/// 打开状态库；库不存在时给可执行的提示（前端首屏要能告诉用户"还没跑过管线"）。
pub fn open(path: &Path) -> Result<StateDb, String> {
    if !path.exists() {
        return Err(format!(
            "学习状态库不存在：{}（先跑 `ariadne generate <领域> --live`）",
            path.display()
        ));
    }
    StateDb::open(path)
}

/// 解析领域行 id；`domain` 为 None 时取最近一次登记的领域。
fn resolve_domain_row(db: &StateDb, domain: Option<&str>) -> Result<String, String> {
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

/// 运行期新增一条路径过程记录（岔路 / 待补）；返回记录行 id。
pub fn add_path_entry(
    path: &Path,
    domain: Option<&str>,
    kind: &str,
    node_id: Option<&str>,
    note: &str,
) -> Result<String, String> {
    let db = open(path)?;
    let id = resolve_domain_row(&db, domain)?;
    db.add_path_entry(&id, kind, node_id, note)
}

/// 标记一条路径记录已解决；返回是否命中未解决记录。
pub fn resolve_path_entry(path: &Path, entry_id: &str) -> Result<bool, String> {
    open(path)?.resolve_path_entry(entry_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_db_reports_actionable_error() {
        let Err(err) = open(Path::new("definitely-not-here.db")) else {
            panic!("库不存在时应当报错");
        };
        assert!(err.contains("学习状态库不存在"), "{err}");
    }

    #[test]
    fn lists_domains_and_reads_snapshot_by_name() {
        let dir = std::env::temp_dir().join(format!("ariadne-core-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        {
            let db = StateDb::open(&path).unwrap();
            db.ensure_domain("Python", "{\"用途\":\"系统入门\"}").unwrap();
        }

        let domains = domains(&path).unwrap();
        assert_eq!(domains.len(), 1);
        assert_eq!(domains[0].name, "Python");

        let snap = snapshot(&path, Some("Python")).unwrap();
        assert_eq!(snap.domain_name.as_deref(), Some("Python"));
        assert_eq!(snap.overview.domain, 1);

        assert!(snapshot(&path, Some("Rust")).unwrap_err().contains("没有领域"));
        assert!(snapshot(&path, None).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_path_entry_round_trip() {
        let dir = std::env::temp_dir().join(format!("ariadne-entry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        {
            let db = StateDb::open(&path).unwrap();
            db.ensure_domain("Python", "{}").unwrap();
        }

        let id = add_path_entry(&path, None, "pending", None, "补个例子").unwrap();
        assert!(id.starts_with("pth_"));
        let snap = snapshot(&path, None).unwrap();
        assert_eq!(snap.path_entries.len(), 1);
        assert!(snap.path_entries[0].resolved_at.is_none());

        assert!(resolve_path_entry(&path, &id).unwrap());
        let snap = snapshot(&path, None).unwrap();
        assert!(snap.path_entries[0].resolved_at.is_some());

        // 类型门槛在 core 之下的 db 层，core 只负责透传错误
        assert!(add_path_entry(&path, None, "乱写", None, "x").is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
