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
