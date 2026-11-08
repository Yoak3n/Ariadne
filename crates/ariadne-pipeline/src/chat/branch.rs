//! 支线操作（总体设计 5.9 的岔路物理隔离）。
//!
//! 支线是**会话层**的结构（事实源在 JSONL），与四张表无关：
//! 支线里产生的卡片/待补照样落进同一个库（**沉淀物回流**），
//! 但对话**不回流**主干——这就是「线性对话承载树状知识」的机制级解法。
//!
//! 折叠时写一条摘要，摘要进主干的状态摘要（见 [`FoldedBranch`]），
//! 支线本身不再占上下文。

use std::path::Path;

// 会话树是支线模块的对外产物（前端画会话树要用），从 cos 转出去：
// src-tauri 只依赖本 crate，不该为了一个读模型再去依赖 cos。
pub use cos::session::BranchNode;

use crate::chat::session::{last_trunk_turn_failed, load_session, save_session};
use crate::chat::state_digest::FoldedBranch;
use crate::chat::tree::{self, SessionNode};

/// 开一条支线：挂在 `parent`（`None` = 主干）之下；返回分支 id。
///
/// 分叉点**显式传入**而不是靠会话游标：`load_session` 会把游标放回主干
/// （重载点不猜，见 `Session::from_events`），靠游标就会把「在支线里再开一条」
/// 静默挂到主干上——树看着对，语义已经错了。
///
/// `fork_seq` 给出时从该点分叉（主线轮卡片的「分支」＝从**那一轮**分叉，传该轮
/// 的 `seq_end`，挂树判据见 [`crate::chat::tree`]）；缺省 = 当前位置末尾。
pub fn open_branch(
    dir: &Path,
    domain: &str,
    label: &str,
    parent: Option<&str>,
    fork_seq: Option<u64>,
) -> Result<String, String> {
    let session = load_session(dir, domain)?;
    // 失败轮之后不允许再开分支：任何追加的支线事件都会让失败轮无法原轮续跑
    // （见 `session::resumable_turn`），「重试本节」就只能另起一张卡。
    // 先重试本节，收口后再开分支。
    if last_trunk_turn_failed(&session) {
        return Err("这一节还没跑完，先重试本节再开分支".to_string());
    }
    if let Some(parent) = parent {
        session
            .enter_branch(Some(parent))
            .map_err(|e| format!("进父分支失败: {e}"))?;
    }
    let fork_seq = fork_seq.unwrap_or_else(|| session.last_seq());
    let id = session
        .open_branch(label, fork_seq)
        .map_err(|e| format!("开支线失败: {e}"))?;
    save_session(&session, dir, domain)?;
    Ok(id)
}

/// 折叠支线：写摘要并关闭，游标交还父分支。
pub fn close_branch(dir: &Path, domain: &str, branch: &str, summary: &str) -> Result<(), String> {
    let session = load_session(dir, domain)?;
    session
        .enter_branch(Some(branch))
        .map_err(|e| format!("进分支失败: {e}"))?;
    session
        .close_branch(summary)
        .map_err(|e| format!("折叠失败: {e}"))?;
    save_session(&session, dir, domain)
}

/// 会话树投影（主干为根）。
pub fn branch_tree(dir: &Path, domain: &str) -> Result<BranchNode, String> {
    Ok(load_session(dir, domain)?.branch_tree())
}

/// 会话树投影（**含轮**，ADR-0008）：读会话 → 纯投影。
///
/// IO 只到「读出事件」为止，分组逻辑全在 [`crate::chat::tree`]（可单测）。
pub fn session_turns(dir: &Path, domain: &str) -> Result<SessionNode, String> {
    let session = load_session(dir, domain)?;
    Ok(tree::session_tree(&session.events()))
}

/// 已折叠支线的摘要（回流主干视野的那一段）。
///
/// 读不动会话时返回空——状态摘要不该因为会话日志坏了就整体不可用。
pub fn folded_branches(dir: &Path, domain: &str) -> Vec<FoldedBranch> {
    load_session(dir, domain)
        .map(|session| folded_of(&session.branch_tree()))
        .unwrap_or_default()
}

/// 从会话树投影里收集已折叠的分支（未折叠的不进主干视野）。
///
/// 与 [`folded_branches`] 同源，但接收已读出的树——调用方已经加载过会话时用这个，
/// 免得为了取摘要再读一次日志。
pub fn folded_of(tree: &BranchNode) -> Vec<FoldedBranch> {
    let mut out = Vec::new();
    for child in &tree.children {
        if let Some(summary) = &child.closed {
            out.push(FoldedBranch {
                label: child.label.clone(),
                summary: summary.clone(),
            });
        }
        out.extend(folded_of(child));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::session::{SessionEventData, TurnEndReason};
    use cos::UserMessage;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ariadne-br-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn open_branch_is_refused_while_the_last_trunk_turn_failed() {
        let dir = temp_dir("failed");
        let session = load_session(&dir, "Python").unwrap();
        session.append(SessionEventData::TurnStart { turn: 1 });
        session.append(SessionEventData::TurnEnd {
            turn: 1,
            reason: TurnEndReason::Error {
                message: "llm: 请求失败".to_string(),
            },
        });
        save_session(&session, &dir, "Python").unwrap();

        let error = open_branch(&dir, "Python", "术语", None, None).unwrap_err();
        assert!(error.contains("重试本节"), "{error}");
        // 拒绝不落任何事件（会话保持原样，失败轮仍可原地续跑）
        let saved = load_session(&dir, "Python").unwrap();
        assert_eq!(saved.events().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_then_close_makes_a_folded_branch() {
        let dir = temp_dir("fold");
        // 主干先有一轮，分叉点才有意义
        let session = load_session(&dir, "Python").unwrap();
        session.append(SessionEventData::UserMessage(UserMessage::new("主干问")));
        save_session(&session, &dir, "Python").unwrap();

        let id = open_branch(&dir, "Python", "装饰器", None, None).unwrap();
        assert_eq!(id, "br_1");
        // 分叉点 = 开支线时的主干末位（这里主干只有那一条 user/message）
        let tree = branch_tree(&dir, "Python").unwrap();
        assert_eq!(tree.children[0].fork_seq, 1, "分叉点应停在主干末位");
        // 未折叠：不进主干视野
        assert!(folded_branches(&dir, "Python").is_empty());

        close_branch(&dir, "Python", &id, "装饰器 = 定义期把函数换成返回值").unwrap();
        let folded = folded_branches(&dir, "Python");
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].label, "装饰器");
        assert_eq!(folded[0].summary, "装饰器 = 定义期把函数换成返回值");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_branches_are_collected_depth_first() {
        let dir = temp_dir("nested");
        let session = load_session(&dir, "Python").unwrap();
        session.append(SessionEventData::UserMessage(UserMessage::new("主干")));
        save_session(&session, &dir, "Python").unwrap();

        // 主干 → 一层 → 二层：二层挂在**一层**下（真的嵌套，不是兄弟）
        let outer = open_branch(&dir, "Python", "一层", None, None).unwrap();
        let inner = open_branch(&dir, "Python", "二层", Some(&outer), None).unwrap();
        close_branch(&dir, "Python", &inner, "二层结论").unwrap();
        close_branch(&dir, "Python", &outer, "一层结论").unwrap();

        let tree = branch_tree(&dir, "Python").unwrap();
        assert_eq!(tree.count(), 3);
        assert_eq!(tree.children.len(), 1, "一层挂在主干下");
        assert_eq!(tree.children[0].children.len(), 1, "二层挂在一层下");
        assert_eq!(tree.children[0].children[0].label, "二层");

        // 折叠摘要按深度优先收集（父先于子）
        let folded = folded_branches(&dir, "Python");
        assert_eq!(folded.len(), 2);
        assert_eq!(folded[0].label, "一层");
        assert_eq!(folded[1].label, "二层");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_session_reads_as_empty_not_error() {
        let dir = temp_dir("none");
        assert!(folded_branches(&dir, "Python").is_empty());
        assert_eq!(branch_tree(&dir, "Python").unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
