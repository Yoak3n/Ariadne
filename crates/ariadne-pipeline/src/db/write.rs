//! 写侧入口：领域登记、图谱落库编排、卡片落库、行为信号。
//!
//! 具体的行插入按职责分在 [`super::write_graph`]（节点/来源/边）、
//! [`super::write_term`]（术语与前置）、[`super::write_path`]（路径状态与过程记录）。

use std::collections::HashMap;

use rusqlite::params;

use super::grade;
use super::types::{CardFlush, GraphInsert, SIGNAL_KINDS};
use super::util::{new_id, now_iso};
use super::write_graph::order_nodes;
use super::StateDb;
use crate::graph::GraphSpec;
use ariadne_agent::domain::{CardRecord, FetchRecord};

impl StateDb {
    /// 登记领域（每次调用 = 新 domain 行）。
    ///
    /// `name` 是**用户学习需求**（稳定键：续跑 / 前端定位）；课程名由 agent 在消歧阶段
    /// 推断后经 [`Self::set_domain_title`] 写入。
    pub fn ensure_domain(&self, name: &str) -> Result<String, String> {
        let id = new_id("dom");
        let now = now_iso();
        super::state::conn(self)
            .execute(
                "INSERT INTO domain (id, name, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
                params![id, name, now],
            )
            .map_err(|e| format!("写 domain 失败: {e}"))?;
        Ok(id)
    }

    /// 写入 agent 从需求 + 资料推断出的课程名（显示名；`name` 仍是需求稳定键）。
    pub fn set_domain_title(&self, domain_id: &str, title: &str) -> Result<(), String> {
        let now = now_iso();
        let changed = super::state::conn(self)
            .execute(
                "UPDATE domain SET title = ?1, updated_at = ?2 WHERE id = ?3",
                params![title.trim(), now, domain_id],
            )
            .map_err(|e| format!("写课程名失败: {e}"))?;
        if changed == 0 {
            return Err(format!("领域行不存在：{domain_id}"));
        }
        Ok(())
    }

    /// 写课程目录（源码 / 实验用；`None` 表示清掉）。
    pub fn set_domain_course_dir(
        &self,
        domain_id: &str,
        course_dir: Option<&str>,
    ) -> Result<(), String> {
        let now = now_iso();
        let changed = super::state::conn(self)
            .execute(
                "UPDATE domain SET course_dir = ?1, updated_at = ?2 WHERE id = ?3",
                params![course_dir, now, domain_id],
            )
            .map_err(|e| format!("写课程目录失败: {e}"))?;
        if changed == 0 {
            return Err(format!("领域行不存在：{domain_id}"));
        }
        Ok(())
    }

    /// 落图谱：node / edge / source / node_source / term / term_prereq /
    /// path_state / path_entry（父先子后，按重算深度排序）。
    ///
    /// 没有抓取台账的调用方（导入外部图谱、测试）走这个入口：来源的三列抓取信息留空。
    pub fn insert_graph(
        &self,
        domain_id: &str,
        spec: &GraphSpec,
        created_by: &str,
    ) -> Result<GraphInsert, String> {
        self.insert_graph_with_fetch(domain_id, spec, created_by, &[])
    }

    /// 落图谱（带本轮**抓取台账**）：只有台账里的 URL 才给来源盖上
    /// `content_hash` / `snippet` / `fetched_at`——模型凭记忆写的 URL 这三列为空。
    ///
    /// **一次事务**：图谱是 7 张表的整体（节点 / 来源 / 挂接 / 边 / 术语 / 路径状态 /
    /// 路径记录），中途失败整块回滚——半张图（节点已落、边与术语缺）比没有图更难收拾。
    pub fn insert_graph_with_fetch(
        &self,
        domain_id: &str,
        spec: &GraphSpec,
        created_by: &str,
        fetched: &[FetchRecord],
    ) -> Result<GraphInsert, String> {
        let now = now_iso();
        let ordered = order_nodes(spec);
        let tx = super::state::conn(self)
            .unchecked_transaction()
            .map_err(|e| format!("开启图谱事务失败: {e}"))?;

        let nodes = Self::insert_nodes(&tx, domain_id, &ordered, created_by, &now)?;
        let (source_rows, fetched_source_count) =
            Self::insert_sources(&tx, domain_id, &spec.sources, fetched, &now)?;
        let link_count = Self::link_node_sources(&tx, &ordered, &nodes.row_ids, &source_rows)?;
        let edge_count =
            Self::insert_edges(&tx, domain_id, spec, &nodes.row_ids, created_by, &now)?;
        let prereq_count =
            Self::insert_terms(&tx, domain_id, spec, &nodes.row_ids, &source_rows, &now)?;
        Self::upsert_path_state(&tx, domain_id, spec, &ordered, &nodes.row_ids, &now)?;
        let path_entry_count =
            Self::insert_path_entries(&tx, domain_id, spec, &nodes.row_ids, &now)?;
        tx.commit().map_err(|e| format!("提交图谱事务失败: {e}"))?;

        Ok(GraphInsert {
            node_count: ordered.len(),
            edge_count,
            term_count: spec.terms.len(),
            source_count: source_rows.len(),
            fetched_source_count,
            link_count,
            prereq_count,
            path_entry_count,
            label_ids: nodes.label_ids,
            root_id: nodes.root_id,
        })
    }

    /// 落卡：把本 run 落下的卡片写入 card 表。
    ///
    /// `anchor_node` 按标签解析，解析不到留 NULL；`source_grade` 按锚点节点
    /// 已挂来源的最高档回填，无来源则按节点依据等级映射（不再恒为「推断」）。
    ///
    /// **幂等**：同域同概念的活跃卡由 `idx_card_domain_concept_active` 唯一约束兜底，
    /// 重复落卡 `DO NOTHING` 跳过并回报在 [`CardFlush::skipped`]——工具层查重只管
    /// 本轮内存，跨轮重复落卡在这里收口。
    pub fn flush_cards(
        &self,
        domain_id: &str,
        cards: &[CardRecord],
        label_ids: &HashMap<String, String>,
    ) -> Result<CardFlush, String> {
        let now = now_iso();
        let mut flush = CardFlush::default();
        for c in cards {
            let anchor = label_ids.get(&c.anchor_node).cloned();
            let grade = match &anchor {
                Some(node_row) => self.card_grade_for_node(node_row)?,
                None => grade::UNKNOWN.to_string(),
            };
            let written = super::state::conn(self)
                .execute(
                    "INSERT INTO card (id, domain_id, concept, one_line, anchor_node_id, source_grade,
                                       reason, origin, doubt_flag, creator_role, creator_turn, creator_branch,
                                       created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?10, ?11, ?12, ?12)
                     ON CONFLICT(domain_id, concept) WHERE retired_at IS NULL DO NOTHING",
                    params![
                        new_id("crd"),
                        domain_id,
                        c.concept,
                        c.one_line,
                        anchor,
                        grade,
                        c.reason,
                        c.origin,
                        c.creator_role,
                        c.creator_turn.to_string(),
                        c.creator_branch,
                        now
                    ],
                )
                .map_err(|e| format!("写 card 失败({}): {e}", c.concept))?;
            if written == 0 {
                flush.skipped.push(c.concept.clone());
            } else {
                flush.inserted += 1;
            }
        }
        Ok(flush)
    }

    /// 记录行为信号（问过什么 / 检查错哪类 / 岔路 / 用户标记）。
    ///
    /// `event_seq` 指回会话事件流（JSONL 行号），用于回溯——不设外键。
    pub fn record_signal(
        &self,
        domain_id: &str,
        kind: &str,
        category: Option<&str>,
        detail: &str,
        event_seq: Option<&str>,
    ) -> Result<String, String> {
        if !SIGNAL_KINDS.contains(&kind) {
            return Err(format!("行为信号类型非法: {kind}（词表 {SIGNAL_KINDS:?}）"));
        }
        let id = new_id("sig");
        super::state::conn(self)
            .execute(
                "INSERT INTO behavior_signal (id, domain_id, kind, category, detail, event_seq, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, domain_id, kind, category, detail, event_seq, now_iso()],
            )
            .map_err(|e| format!("写 behavior_signal 失败: {e}"))?;
        Ok(id)
    }
}
