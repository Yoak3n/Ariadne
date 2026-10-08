//! 支线操作 IPC 命令（线②交流线，设计 5.9 的岔路物理隔离）。
//!
//! 薄适配：解析库路径 → 调 [`crate::core::learning_branch`] → 回结果。
//! 支线是会话层结构，读写都在 `session.jsonl`，不碰四张表。
//!
//! 注意：领域是**必填**——会话日志按领域分目录，没有领域就没有会话树。

use ariadne_pipeline::chat::branch::BranchNode;
use ariadne_pipeline::chat::tree::SessionNode;

use crate::core::learning_branch;

use super::learning::resolve_db;

/// 会话树投影（主干为根）；给前端画会话树 / mini-map。
#[tauri::command]
pub fn learning_branch_tree(db: Option<String>, domain: String) -> Result<BranchNode, String> {
    learning_branch::tree(&resolve_db(db), &domain)
}

/// 会话树投影（**含轮**，ADR-0008）：分支与轮两种节点，前端照着画两种卡片。
#[tauri::command]
pub fn learning_session_turns(db: Option<String>, domain: String) -> Result<SessionNode, String> {
    learning_branch::turns(&resolve_db(db), &domain)
}

/// 开一条支线；返回分支 id（随后用 `learning_chat(branch = id)` 在里面说话）。
///
/// `parent` 给出分支 id 时挂在那条支线下面（缺省挂主干）。
#[tauri::command]
pub fn learning_branch_open(
    db: Option<String>,
    domain: String,
    label: String,
    parent: Option<String>,
) -> Result<String, String> {
    let id = learning_branch::open(&resolve_db(db), &domain, &label, parent.as_deref())?;
    log::info!(
        "[branch] 已开支线 {id}（{label}，挂在 {} 下）：领域={domain}",
        parent.as_deref().unwrap_or("主干")
    );
    Ok(id)
}

/// 折叠一条支线（写摘要并关闭）；摘要随即进入主干的状态摘要。
#[tauri::command]
pub fn learning_branch_close(
    db: Option<String>,
    domain: String,
    branch: String,
    summary: String,
) -> Result<(), String> {
    learning_branch::close(&resolve_db(db), &domain, &branch, &summary)?;
    log::info!("[branch] 已折叠 {branch}：领域={domain}");
    Ok(())
}
