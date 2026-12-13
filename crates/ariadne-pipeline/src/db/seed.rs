//! 用户框架落库：把一份 `FrameworkDraft` 写成一门课的种子图。
//!
//! 与生成期 `insert_graph` 的分工：这里只写**用户给的结构**——不写规格、不写来源、
//! 不套 5–8 分支（分支数由用户决定），只守一棵根、label 唯一、深度 ≤4。
//! 节点 `created_by='user'`，后续生成/补齐靠它识别「用户参与过框架」。

use rusqlite::params;
use serde::Serialize;

use ariadne_agent::domain::{validate_course_title, validate_draft, DraftNode, FrameworkDraft};

use super::util::now_iso;
use super::StateDb;

/// 种子图落库结果。
#[derive(Debug, Clone, Serialize)]
pub struct SeedReport {
    /// 领域行 id。
    pub domain_id: String,
    /// 节点数（含根）。
    pub node_count: usize,
    /// 一级分支数（根的直接孩子）。
    pub branch_count: usize,
    /// 最大深度（根 = 1）。
    pub depth_max: u32,
}

impl StateDb {
    /// 新建一门课并写入用户框架。
    ///
    /// `domain` 是用户需求原文（稳定键）；`title` 是课程显示名。
    /// 只接受空领域：已有未撤下节点时拒绝（避免把两套框架叠在一起）。
    pub fn seed_framework(
        &self,
        domain: &str,
        title: &str,
        draft: &FrameworkDraft,
    ) -> Result<SeedReport, String> {
        let draft = validate_draft(draft.clone())?;
        let title = if title.trim().is_empty() {
            draft.title.clone()
        } else {
            validate_course_title(title)?
        };
        let domain_id = self.ensure_domain(domain)?;
        if self.has_live_nodes(&domain_id)? {
            return Err("这个学习需求下已经有框架了；请用「继续补齐」或在工作台里改".to_string());
        }
        self.set_domain_title(&domain_id, &title)?;

        let tx = super::transaction(self)?;
        let mut index = 0i64;
        let mut count = 0usize;
        insert_tree(
            &tx,
            &domain_id,
            &draft.root,
            None,
            1,
            &mut index,
            &mut count,
        )?;
        tx.commit().map_err(|e| format!("提交框架事务失败: {e}"))?;

        Ok(SeedReport {
            domain_id,
            node_count: count,
            branch_count: draft.branch_count(),
            depth_max: draft.depth(),
        })
    }
}

/// 前序插入一棵子树；`sort_index` 就是前序序号（阅读序 = 用户大纲顺序）。
fn insert_tree(
    conn: &rusqlite::Connection,
    domain_id: &str,
    node: &DraftNode,
    parent_id: Option<&str>,
    depth: u32,
    index: &mut i64,
    count: &mut usize,
) -> Result<String, String> {
    let row_id = super::insert_node_on(
        conn,
        domain_id,
        &node.label,
        None,
        parent_id,
        depth as i64,
        "属推断待验",
        "user",
    )?;
    conn.execute(
        "UPDATE node SET sort_index = ?1, updated_at = ?2 WHERE id = ?3",
        params![*index, now_iso(), row_id],
    )
    .map_err(|e| format!("写入框架顺序失败（{}）: {e}", node.label))?;
    *index += 1;
    *count += 1;
    for child in &node.children {
        insert_tree(
            conn,
            domain_id,
            child,
            Some(&row_id),
            depth + 1,
            index,
            count,
        )?;
    }
    Ok(row_id)
}
