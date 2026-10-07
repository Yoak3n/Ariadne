//! 学习状态**读侧** IPC 命令：薄适配——解析库路径、调 core、回 DTO。
//!
//! 这里**不写业务分支**：路径解析归 [`crate::config::paths`]，投影归
//! [`crate::core::learning_state`]，返回类型直接复用管线 crate 的 `Serialize` 形状。
//! 写侧在 [`super::learning_edit`]。

use std::path::PathBuf;

use ariadne_pipeline::db::{DomainRow, Snapshot, Trash};

use crate::config::{paths, settings};
use crate::core::learning_state;

/// 库路径：前端可显式指定（开发期指向 `runs/`），缺省走应用数据目录。
pub(super) fn resolve_db(override_path: Option<String>) -> PathBuf {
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

/// 上次打开过的库路径（粘性；没设过 → null）。
#[tauri::command]
pub fn learning_saved_db_path() -> Option<String> {
    settings::load().db_path
}

/// 记住这次打开的库路径（空白 = 清掉，回到默认库）。
#[tauri::command]
pub fn learning_save_db_path(path: Option<String>) -> Result<(), String> {
    settings::remember_db_path_at(&settings::settings_path(), path)
}

/// 全部领域（领域选择器用）。
#[tauri::command]
pub fn learning_domains(db: Option<String>) -> Result<Vec<DomainRow>, String> {
    learning_state::domains(&resolve_db(db))
}

/// 一个领域的完整快照（`domain` 缺省取最近一次登记的领域）。
#[tauri::command]
pub fn learning_snapshot(db: Option<String>, domain: Option<String>) -> Result<Snapshot, String> {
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

/// 回收站：已撤下的节点与卡片（可恢复）。
#[tauri::command]
pub fn learning_trash(db: Option<String>, domain: Option<String>) -> Result<Trash, String> {
    learning_state::trash(&resolve_db(db), domain.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_pipeline::db::StateDb;

    /// 命令层是薄适配，可直接调用以覆盖 IPC 的参数形状与往返。
    #[test]
    fn snapshot_command_round_trips() {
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
        assert_eq!(learning_domains(db.clone()).unwrap().len(), 1);
        assert!(learning_trash(db, None).unwrap().nodes.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 库路径解析：显式覆盖优先，空串视同未指定。
    #[test]
    fn resolve_db_prefers_explicit_path() {
        assert_eq!(
            resolve_db(Some("  x.db  ".into())),
            PathBuf::from("  x.db  ")
        );
        assert_eq!(resolve_db(Some("   ".into())), paths::state_db_path());
        assert_eq!(resolve_db(None), paths::state_db_path());
    }
}
