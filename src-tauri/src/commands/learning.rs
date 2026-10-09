//! 学习状态**读侧** IPC 命令：薄适配——调 core、回 DTO。
//!
//! 这里**不写业务分支**：库路径就是应用数据目录下的 `state.db`（[`crate::config::paths`]），
//! 投影归 [`crate::core::learning_state`]，返回类型直接复用管线 crate 的 `Serialize` 形状。
//! 写侧在 [`super::learning_edit`]。

use ariadne_pipeline::db::{DomainRow, Snapshot, Trash};

use crate::config::paths;
use crate::core::learning_state;

/// 全部领域（领域选择器用）。
#[tauri::command]
pub fn learning_domains() -> Result<Vec<DomainRow>, String> {
    learning_state::domains(&paths::state_db_path())
}

/// 一个领域的完整快照（`domain` 缺省取最近一次登记的领域）。
#[tauri::command]
pub fn learning_snapshot(domain: Option<String>) -> Result<Snapshot, String> {
    let path = paths::state_db_path();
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
pub fn learning_trash(domain: Option<String>) -> Result<Trash, String> {
    learning_state::trash(&paths::state_db_path(), domain.as_deref())
}
