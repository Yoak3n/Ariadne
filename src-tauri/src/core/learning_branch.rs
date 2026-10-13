//! 支线操作（线②交流线，设计 5.9 的岔路物理隔离）的桌面端入口。
//!
//! 与 [`crate::core::learning_chat`] 同层同形：定好会话目录，转调管线 crate。
//! 支线是**会话层**结构（事实源在 `session.jsonl`），不碰四张表。

use std::path::Path;

use ariadne_pipeline::chat::branch;
use ariadne_pipeline::chat::tree::SessionNode;

use crate::config::paths::chat_session_dir;

/// 会话树投影（含轮，ADR-0008）：分支与轮两种节点，子分支挂在它分叉的那一轮下。
pub fn turns(db_path: &Path, domain: &str) -> Result<SessionNode, String> {
    branch::session_turns(&chat_session_dir(db_path, domain), domain)
}

/// 开一条支线（挂在 `parent` 之下；`None` = 主干）；返回分支 id。
///
/// `fork_seq` 给出时从该点分叉（主线轮卡片的「分支」＝从那一轮分叉）；
/// 缺省 = 当前位置末尾。
pub fn open(
    db_path: &Path,
    domain: &str,
    label: &str,
    parent: Option<&str>,
    fork_seq: Option<u64>,
) -> Result<String, String> {
    branch::open_branch(
        &chat_session_dir(db_path, domain),
        domain,
        label,
        parent,
        fork_seq,
    )
}

/// 折叠一条支线：写摘要并关闭，摘要随即进入主干的状态摘要。
pub fn close(db_path: &Path, domain: &str, branch_id: &str, summary: &str) -> Result<(), String> {
    branch::close_branch(
        &chat_session_dir(db_path, domain),
        domain,
        branch_id,
        summary,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ariadne-core-br-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 轮投影：空会话只有主干，没有轮。
    #[test]
    fn empty_session_has_no_turns() {
        let dir = temp_dir("turns-empty");
        let db = dir.join("state.db");
        let tree = turns(&db, "Python").unwrap();
        assert_eq!(tree.kind, ariadne_pipeline::chat::tree::NodeKind::Branch);
        assert_eq!(tree.id, "trunk");
        assert!(tree.children.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 开→折叠：树上多一条分支节点，折叠后带摘要（前端会话树的形状）。
    #[test]
    fn open_then_close_shows_up_in_the_tree() {
        let dir = temp_dir("openclose");
        let db = dir.join("state.db");

        let id = open(&db, "Python", "装饰器", None, None).unwrap();
        assert_eq!(id, "br_1");
        let opened = turns(&db, "Python").unwrap();
        assert_eq!(opened.children.len(), 1);
        assert_eq!(opened.children[0].id, "br_1");
        assert_eq!(opened.children[0].label, "装饰器");
        assert!(opened.children[0].closed.is_none(), "未折叠时没有摘要");

        close(&db, "Python", &id, "装饰器 = 定义期执行 f = deco(f)").unwrap();
        let closed = turns(&db, "Python").unwrap();
        assert_eq!(
            closed.children[0].closed.as_deref(),
            Some("装饰器 = 定义期执行 f = deco(f)")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 分叉点显式传入：在支线里再开一条，挂在那条支线**下面**（不是又挂回主干）。
    #[test]
    fn a_branch_can_fork_from_another_branch() {
        let dir = temp_dir("nest");
        let db = dir.join("state.db");

        let outer = open(&db, "Python", "一层", None, None).unwrap();
        let inner = open(&db, "Python", "二层", Some(&outer), None).unwrap();
        assert_eq!(inner, "br_2");

        let tree = turns(&db, "Python").unwrap();
        assert_eq!(tree.children.len(), 1, "一层在主干下");
        let outer = &tree.children[0];
        assert_eq!(outer.id, "br_1");
        assert_eq!(
            outer.children.len(),
            1,
            "二层在一层下（空会话里 fork_seq=0，定位不到轮）"
        );
        assert_eq!(outer.children[0].id, "br_2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
