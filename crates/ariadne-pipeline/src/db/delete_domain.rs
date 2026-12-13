//! 课程级硬删除（用户显式删除整门课；见 ADR-0017）。
//!
//! 与节点 / 卡片的 retire 不同，这是库里**唯一**的硬删除入口：课程是顶层容器，
//! 软删除会让同名再生成复用旧会话 / 资料目录。删除按「子表先、外键后」顺序
//! 在一个事务里完成；失败整体回滚，绝不关外键。

use rusqlite::params;

use super::StateDb;

/// 一次课程删除的行数报告（命令层只记日志，不返回前端）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DomainDelete {
    pub nodes: usize,
    pub edges: usize,
    pub sources: usize,
    pub node_sources: usize,
    pub terms: usize,
    pub term_prereqs: usize,
    pub term_aliases: usize,
    pub path_states: usize,
    pub path_entries: usize,
    pub signals: usize,
    pub plans: usize,
    pub steps: usize,
    pub cards: usize,
    pub chapter_specs: usize,
    pub notes: usize,
    pub quiz_attempts: usize,
}

impl StateDb {
    /// 删除一个领域及其全部子行；不存在的 id 报错，事务整体回滚。
    pub fn delete_domain(&self, domain_id: &str) -> Result<DomainDelete, String> {
        let tx = super::state::conn(self)
            .unchecked_transaction()
            .map_err(|e| format!("开启删除事务失败: {e}"))?;

        // 1. 连接表与别名表：别名单独带 domain_id；term_prereq / node_source 任一侧属于本域都删。
        //    跨域悬空引用一并清掉，否则外键会整门卡住删除。
        let term_aliases = delete(
            &tx,
            "DELETE FROM term_alias WHERE domain_id = ?1",
            domain_id,
            "term_alias",
        )?;
        let term_prereqs = delete(
            &tx,
            "DELETE FROM term_prereq
             WHERE term_id IN (SELECT id FROM term WHERE domain_id = ?1)
                OR prereq_term_id IN (SELECT id FROM term WHERE domain_id = ?1)",
            domain_id,
            "term_prereq",
        )?;
        let node_sources = delete(
            &tx,
            "DELETE FROM node_source
             WHERE node_id IN (SELECT id FROM node WHERE domain_id = ?1)
                OR source_id IN (SELECT id FROM source WHERE domain_id = ?1)",
            domain_id,
            "node_source",
        )?;

        // 2. 引用 node / plan 的子表（都早于 node 删除）。
        let chapter_specs = delete(
            &tx,
            "DELETE FROM chapter_spec WHERE domain_id = ?1",
            domain_id,
            "chapter_spec",
        )?;
        let cards = delete(
            &tx,
            "DELETE FROM card WHERE domain_id = ?1",
            domain_id,
            "card",
        )?;
        let notes = delete(
            &tx,
            "DELETE FROM note WHERE domain_id = ?1",
            domain_id,
            "note",
        )?;
        let quiz_attempts = delete(
            &tx,
            "DELETE FROM quiz_attempt WHERE domain_id = ?1",
            domain_id,
            "quiz_attempt",
        )?;
        let path_entries = delete(
            &tx,
            "DELETE FROM path_entry WHERE domain_id = ?1",
            domain_id,
            "path_entry",
        )?;
        let path_states = delete(
            &tx,
            "DELETE FROM path_state WHERE domain_id = ?1",
            domain_id,
            "path_state",
        )?;
        let edges = delete(
            &tx,
            "DELETE FROM edge WHERE domain_id = ?1",
            domain_id,
            "edge",
        )?;

        // 3. term 引用 node 与 source，必须早于两者。
        let terms = delete(
            &tx,
            "DELETE FROM term WHERE domain_id = ?1",
            domain_id,
            "term",
        )?;

        // 4. 先断开 parent_id 自引用，再删节点。
        tx.execute(
            "UPDATE node SET parent_id = NULL WHERE domain_id = ?1",
            params![domain_id],
        )
        .map_err(|e| format!("断开节点父链失败: {e}"))?;
        let nodes = delete(
            &tx,
            "DELETE FROM node WHERE domain_id = ?1",
            domain_id,
            "node",
        )?;
        let sources = delete(
            &tx,
            "DELETE FROM source WHERE domain_id = ?1",
            domain_id,
            "source",
        )?;

        // 5. 研究与行为记录（步骤早于计划）。
        let steps = delete(
            &tx,
            "DELETE FROM research_step WHERE domain_id = ?1",
            domain_id,
            "research_step",
        )?;
        let plans = delete(
            &tx,
            "DELETE FROM research_plan WHERE domain_id = ?1",
            domain_id,
            "research_plan",
        )?;
        let signals = delete(
            &tx,
            "DELETE FROM behavior_signal WHERE domain_id = ?1",
            domain_id,
            "behavior_signal",
        )?;

        // 6. 根行最后；恰好一行，否则说明行已经不在了。
        let domains = delete(&tx, "DELETE FROM domain WHERE id = ?1", domain_id, "domain")?;
        if domains != 1 {
            return Err(format!("领域 {domain_id} 不存在（删除 {domains} 行）"));
        }

        tx.commit().map_err(|e| format!("删除事务提交失败: {e}"))?;
        Ok(DomainDelete {
            nodes,
            edges,
            sources,
            node_sources,
            terms,
            term_prereqs,
            term_aliases,
            path_states,
            path_entries,
            signals,
            plans,
            steps,
            cards,
            chapter_specs,
            notes,
            quiz_attempts,
        })
    }
}

fn delete(
    tx: &rusqlite::Transaction<'_>,
    sql: &str,
    domain_id: &str,
    what: &str,
) -> Result<usize, String> {
    tx.execute(sql, params![domain_id])
        .map_err(|e| format!("删除{what}失败: {e}"))
}
