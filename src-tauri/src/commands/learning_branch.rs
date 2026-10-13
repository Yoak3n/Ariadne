//! 支线操作 IPC 命令（线②交流线，设计 5.9 的岔路物理隔离）。
//!
//! 薄适配：调 [`crate::core::learning_branch`] → 回结果。
//! 支线是会话层结构，读写都在 `session.jsonl`，不碰四张表。
//!
//! 注意：领域是**必填**——会话日志按领域分目录，没有领域就没有会话树。

use ariadne_pipeline::chat::tree::SessionNode;

use crate::config::paths;
use crate::core::learning_branch;

/// 会话树投影（**含轮**，ADR-0008）：分支与轮两种节点，前端照着画两种卡片。
#[tauri::command]
pub fn learning_session_turns(domain: String) -> Result<SessionNode, String> {
    learning_branch::turns(&paths::state_db_path(), &domain)
}

/// 开一条支线；返回分支 id（随后用 `learning_chat(branch = id)` 在里面说话）。
///
/// `parent` 给出分支 id 时挂在那条支线下面（缺省挂主干）。
/// `fork_seq` 给出时从该点分叉（主线轮卡片的「分支」传该轮 `seqEnd`）；缺省 = 末尾。
#[tauri::command]
pub fn learning_branch_open(
    domain: String,
    label: String,
    parent: Option<String>,
    fork_seq: Option<u64>,
) -> Result<String, String> {
    let id = learning_branch::open(
        &paths::state_db_path(),
        &domain,
        &label,
        parent.as_deref(),
        fork_seq,
    )?;
    log::info!(
        "[branch] 已开支线 {id}（{label}，挂在 {} 下）：领域={domain}",
        parent.as_deref().unwrap_or("主干")
    );
    Ok(id)
}

/// 折叠一条支线（写摘要并关闭）；摘要随即进入主干的状态摘要。
#[tauri::command]
pub fn learning_branch_close(
    domain: String,
    branch: String,
    summary: String,
) -> Result<(), String> {
    learning_branch::close(&paths::state_db_path(), &domain, &branch, &summary)?;
    log::info!("[branch] 已折叠 {branch}：领域={domain}");
    Ok(())
}
