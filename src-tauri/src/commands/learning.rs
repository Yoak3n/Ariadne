//! 学习状态相关 IPC 命令：薄适配——解析库路径、调 core、回 DTO。
//!
//! 这里**不写业务分支**：路径解析归 [`crate::config::paths`]，投影归
//! [`crate::core::learning_state`]，返回类型直接复用管线 crate 的 `Serialize` 形状。

use std::path::PathBuf;

use ariadne_pipeline::db::{DomainRow, Snapshot};

use crate::config::paths;
use crate::core::learning_state;

/// 库路径：前端可显式指定（开发期指向 `runs/`），缺省走应用数据目录。
fn resolve_db(override_path: Option<String>) -> PathBuf {
    override_path
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(paths::state_db_path)
}

/// 当前默认学习状态库路径（前端首屏提示用）。
#[tauri::command]
pub fn learning_db_path() -> String {
    paths::state_db_path().display().to_string()
}

/// 全部领域（领域选择器用）。
#[tauri::command]
pub fn learning_domains(db: Option<String>) -> Result<Vec<DomainRow>, String> {
    learning_state::domains(&resolve_db(db))
}

/// 一个领域的完整快照（`domain` 缺省取最近一次登记的领域）。
#[tauri::command]
pub fn learning_snapshot(
    db: Option<String>,
    domain: Option<String>,
) -> Result<Snapshot, String> {
    let path = resolve_db(db);
    let snap = match learning_state::snapshot(&path, domain.as_deref()) {
        Ok(snap) => snap,
        Err(e) => {
            log::warn!("[learning] 读取状态库失败 {}: {e}", path.display());
            return Err(e);
        }
    };
    log::info!(
        "[learning] 快照 {}（领域={:?}）：节点 {} / 边 {} / 来源 {} / 术语 {} / 路径记录 {} / 信号 {} / 卡片 {}",
        path.display(),
        snap.domain_name,
        snap.overview.node,
        snap.overview.edge,
        snap.overview.source,
        snap.overview.term,
        snap.overview.path_entry,
        snap.overview.behavior_signal,
        snap.overview.card
    );
    Ok(snap)
}

/// 运行期新增一条路径过程记录（岔路 / 待补）；返回记录行 id。
#[tauri::command]
pub fn learning_add_path_entry(
    db: Option<String>,
    domain: Option<String>,
    kind: String,
    node_id: Option<String>,
    note: String,
) -> Result<String, String> {
    learning_state::add_path_entry(
        &resolve_db(db),
        domain.as_deref(),
        &kind,
        node_id.as_deref(),
        &note,
    )
}

/// 标记一条路径记录已解决；返回是否命中未解决记录。
#[tauri::command]
pub fn learning_resolve_path_entry(db: Option<String>, entry_id: String) -> Result<bool, String> {
    learning_state::resolve_path_entry(&resolve_db(db), &entry_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_pipeline::db::StateDb;

    /// 命令层是薄适配，可直接调用以覆盖 IPC 的参数形状与往返。
    #[test]
    fn path_entry_commands_round_trip() {
        let dir = std::env::temp_dir().join(format!("ariadne-cmd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        {
            let db = StateDb::open(&path).unwrap();
            db.ensure_domain("Python", "{}").unwrap();
        }
        let db = Some(path.to_string_lossy().to_string());

        let snap = learning_snapshot(db.clone(), None).unwrap();
        assert_eq!(snap.domain_name.as_deref(), Some("Python"));
        assert!(snap.path_entries.is_empty());

        let id = learning_add_path_entry(
            db.clone(),
            None,
            "pending".into(),
            None,
            "补个例子".into(),
        )
        .unwrap();
        assert!(learning_snapshot(db.clone(), None).unwrap().path_entries.len() == 1);

        assert!(learning_resolve_path_entry(db.clone(), id).unwrap());
        let after = learning_snapshot(db.clone(), None).unwrap();
        assert!(after.path_entries[0].resolved_at.is_some());

        // 门槛错误应原样冒到 IPC 边界
        assert!(learning_add_path_entry(db, None, "乱写".into(), None, "x".into()).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 库路径解析：显式覆盖优先，空串视同未指定。
    #[test]
    fn resolve_db_prefers_explicit_path() {
        assert_eq!(resolve_db(Some("  x.db  ".into())), PathBuf::from("  x.db  "));
        assert_eq!(resolve_db(Some("   ".into())), paths::state_db_path());
        assert_eq!(resolve_db(None), paths::state_db_path());
    }
}
