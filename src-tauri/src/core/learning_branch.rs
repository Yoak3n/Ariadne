//! 支线操作（线②交流线，设计 5.9 的岔路物理隔离）的桌面端入口。
//!
//! 与 [`crate::core::learning_chat`] 同层同形：定好会话目录，转调管线 crate。
//! 支线是**会话层**结构（事实源在 `session.jsonl`），不碰四张表。

use std::path::Path;

use ariadne_pipeline::chat::branch::{self, BranchNode};
use ariadne_pipeline::chat::tree::SessionNode;

use crate::config::paths::chat_session_dir;

/// 会话树投影（主干为根）；给前端画会话树 / mini-map。
pub fn tree(db_path: &Path, domain: &str) -> Result<BranchNode, String> {
    branch::branch_tree(&chat_session_dir(db_path, domain), domain)
}

/// 会话树投影（含轮，ADR-0008）：分支与轮两种节点，子分支挂在它分叉的那一轮下。
pub fn turns(db_path: &Path, domain: &str) -> Result<SessionNode, String> {
    branch::session_turns(&chat_session_dir(db_path, domain), domain)
}

/// 开一条支线（挂在 `parent` 之下；`None` = 主干）；返回分支 id。
pub fn open(
    db_path: &Path,
    domain: &str,
    label: &str,
    parent: Option<&str>,
) -> Result<String, String> {
    branch::open_branch(&chat_session_dir(db_path, domain), domain, label, parent)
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

    /// 空会话也能画出树：只有主干一个节点，不该报错。
    #[test]
    fn empty_session_projects_a_trunk_only_tree() {
        let dir = temp_dir("empty");
        let db = dir.join("state.db");
        let tree = tree(&db, "Python").unwrap();
        assert!(tree.is_trunk());
        assert_eq!(tree.count(), 1);
        assert!(tree.children.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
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

    /// 开→折叠：树里出现一个带摘要的子节点（前端会话树的形状）。
    #[test]
    fn open_then_close_shows_up_in_the_tree() {
        let dir = temp_dir("openclose");
        let db = dir.join("state.db");

        let id = open(&db, "Python", "装饰器", None).unwrap();
        assert_eq!(id, "br_1");
        let opened = tree(&db, "Python").unwrap();
        assert_eq!(opened.children.len(), 1);
        assert_eq!(opened.children[0].label, "装饰器");
        assert!(opened.children[0].closed.is_none(), "未折叠时没有摘要");

        close(&db, "Python", &id, "装饰器 = 定义期执行 f = deco(f)").unwrap();
        let closed = tree(&db, "Python").unwrap();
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

        let outer = open(&db, "Python", "一层", None).unwrap();
        let inner = open(&db, "Python", "二层", Some(&outer)).unwrap();
        assert_eq!(inner, "br_2");

        let tree = tree(&db, "Python").unwrap();
        assert_eq!(tree.children.len(), 1, "一层在主干下");
        assert_eq!(tree.children[0].children.len(), 1, "二层在一层下");
        assert_eq!(tree.children[0].children[0].id.as_deref(), Some("br_2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// IPC 线上形状：字段名必须与 `src/types.ts` 的 `BranchNode` 镜像一致。
    ///
    /// 前端按 `forkSeq`（camelCase）读分叉点——cos 侧用的是逐字段 `rename` 而不是
    /// `rename_all`，改字段时容易漏，所以这里把契约钉在测试里。
    #[test]
    fn branch_node_wire_shape_matches_the_ts_mirror() {
        let dir = temp_dir("wire");
        let db = dir.join("state.db");
        let id = open(&db, "Python", "装饰器", None).unwrap();
        close(&db, "Python", &id, "定义期执行").unwrap();

        let json = serde_json::to_value(tree(&db, "Python").unwrap()).unwrap();
        // 主干：id/parent/closed 都是 null，label 为 trunk，forkSeq 为 0
        assert!(json["id"].is_null());
        assert!(json["parent"].is_null());
        assert!(json["closed"].is_null());
        assert_eq!(json["label"], "trunk");
        assert_eq!(json["forkSeq"], 0);

        let child = &json["children"][0];
        assert_eq!(child["id"], "br_1");
        assert_eq!(child["label"], "装饰器");
        assert_eq!(child["closed"], "定义期执行");
        // 空会话里开支线，分叉点就是 0（主干还没有任何事件）——
        // 分叉点随主干推进而前移，那部分语义在管线的测试里断言。
        assert_eq!(child["forkSeq"], 0);
        assert!(child["children"].as_array().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
