//! 线① 的「分章规格」阶段（P3）：为图谱节点产出 chapter_spec——写作阶段的输入。
//!
//! 与图谱**同形、有序、层级分明**（用户 2026-10-08 要求）：
//! - **同形**：一条规格对应一个节点（1:1）；
//! - **有序**：`order_index` 与图谱阅读序同源（与 [`StateDb::list_nodes`] 同序，0 起）；
//! - **层级分明**：`role` 由深度推出（1=章 / 2=节 / 3=条目），校验时**重算**并对齐。
//!
//! 图依赖的校验全在 flush 关口（本模块）：角色 / 序号 / 前置（依赖边）/ 术语（term 表）/
//! 证据（必须是已抓取过的来源）。被拒的规格逐条留痕；覆盖率（缺哪些节点）进信号。
//!
//! 「提纲活文档」在当前架构下的口径：图谱本身可被轻编辑（撤下=retire 留痕、可恢复），
//! 分章规格按 `(domain, node)` **幂等可刷新**——图变了重跑本阶段即刷新；覆盖率缺口有信号。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use cos::agent::Agent;
use cos::{run_turn, UserMessage};

use ariadne_agent::domain::{ChapterSpec, ChapterSpecStore};

use super::spec_task::{node_expectations, sources_material, spec_task, NodeExpectation};
use super::turn::StageSink;
use crate::db::{ChapterSpecInput, StateDb};
use crate::run::emit_note;

/// 阶段产物（编排层汇总留痕）。
pub(super) struct SpecOutcome {
    /// 本轮落库条数。
    pub(super) accepted: usize,
    /// 拒收条数（图依赖校验）。
    pub(super) rejected: usize,
    /// 未覆盖节点数（本次范围内没有规格的）。
    pub(super) missing: usize,
    /// 未覆盖节点 id（补规格报告用）。
    pub(super) missing_node_ids: Vec<String>,
    /// 逐条拒收说明。
    pub(super) rejections: Vec<String>,
    /// 图谱为空（构建阶段未落库）——规格阶段没有输入，不算成功。
    pub(super) graph_empty: bool,
}

/// 本轮补规格的范围。
#[derive(Clone, Copy)]
pub(super) enum SpecScope<'a> {
    /// 全图（生成线的分章规格阶段）。
    All,
    /// 只补缺规格的节点。
    Missing,
    /// 只补指定节点。
    Only(&'a [String]),
}

/// 跑分章规格阶段（全图）。
pub(super) async fn run_spec_stage(
    agent: &Arc<dyn Agent>,
    db: &StateDb,
    domain_id: &str,
    store: &ChapterSpecStore,
    sink: &StageSink<'_>,
    domain: &str,
    brief: &str,
) -> Result<SpecOutcome, String> {
    run_spec_stage_for(
        agent,
        db,
        domain_id,
        store,
        sink,
        domain,
        brief,
        SpecScope::All,
    )
    .await
}

/// 跑分章规格阶段（可限定范围）：任务只列范围内节点；校验仍对照全图。
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_spec_stage_for(
    agent: &Arc<dyn Agent>,
    db: &StateDb,
    domain_id: &str,
    store: &ChapterSpecStore,
    sink: &StageSink<'_>,
    domain: &str,
    brief: &str,
    scope: SpecScope<'_>,
) -> Result<SpecOutcome, String> {
    let expectations = node_expectations(db, domain_id)?;
    if expectations.is_empty() {
        emit_note("spec", "图谱为空（构建阶段未落库）：分章规格未产出");
        return Ok(SpecOutcome {
            accepted: 0,
            rejected: 0,
            missing: 0,
            missing_node_ids: Vec::new(),
            rejections: Vec::new(),
            graph_empty: true,
        });
    }

    let covered_before: HashSet<String> = db
        .list_chapter_specs(domain_id)?
        .into_iter()
        .map(|spec| spec.node_id)
        .collect();
    let selected: Vec<NodeExpectation> = match scope {
        SpecScope::All => expectations.clone(),
        SpecScope::Missing => expectations
            .iter()
            .filter(|node| !covered_before.contains(&node.node_id))
            .cloned()
            .collect(),
        SpecScope::Only(ids) => {
            let unknown: Vec<&str> = ids
                .iter()
                .filter(|id| !expectations.iter().any(|node| &node.node_id == *id))
                .map(String::as_str)
                .collect();
            if !unknown.is_empty() {
                return Err(format!("这些节点不在图谱里：{}", unknown.join("、")));
            }
            expectations
                .iter()
                .filter(|node| ids.iter().any(|id| id == &node.node_id))
                .cloned()
                .collect()
        }
    };
    if selected.is_empty() {
        emit_note("spec", "没有需要补规格的节点（范围内已全部覆盖）");
        return Ok(SpecOutcome {
            accepted: 0,
            rejected: 0,
            missing: 0,
            missing_node_ids: Vec::new(),
            rejections: Vec::new(),
            graph_empty: false,
        });
    }
    let selected_ids: HashSet<&str> = selected.iter().map(|node| node.node_id.as_str()).collect();

    // 摘要与校验共用的材料：来源（含「是否已抓取」）、术语表。
    let sources = db.list_sources(domain_id)?;
    let fetched_source_ids: HashSet<String> = sources
        .iter()
        .filter(|s| s.fetched_at.is_some())
        .map(|s| s.id.clone())
        .collect();
    let term_names: HashSet<String> = db
        .list_terms(domain_id)?
        .iter()
        .map(|t| t.term.clone())
        .collect();

    let mut task = spec_task(&selected, &sources_material(&sources), &term_names, domain);
    match scope {
        SpecScope::All => {}
        SpecScope::Missing => task.push_str(
            "\n\n本轮只补**缺分章规格**的上面这些节点；其他节点已有规格，不要提交。\
             order_index 是全局阅读序，不要重新编号。",
        ),
        SpecScope::Only(_) => task.push_str(
            "\n\n本轮只补**上面这些指定节点**；不要提交范围外的节点。\
             order_index 是全局阅读序，不要重新编号。",
        ),
    }
    if !brief.trim().is_empty() {
        task.push_str("\n\n## 学习需求澄清（用户已确认）\n");
        task.push_str(brief.trim());
    }
    // 网关偶发瞬时连接错误（实见两次）：失败立即重试一次，不整段放弃
    let mut summary = run_turn(agent, UserMessage::new(task.clone()), sink.cancel.as_ref()).await;
    if summary.error.is_some() {
        let error = summary.error.clone().unwrap_or_default();
        emit_note("spec", format!("分章规格轮次失败（重试一次）: {error}"));
        summary = run_turn(
            agent,
            UserMessage::new(format!(
                "{task}\n\n（上一轮模型调用失败：{error}；请完整输出。）"
            )),
            sink.cancel.as_ref(),
        )
        .await;
    }
    if let Some(error) = &summary.error {
        emit_note("spec", format!("分章规格轮次失败: {error}"));
    }

    // 拒收留痕（工具层）+ 图依赖校验（本层）。
    let mut rejections = Vec::new();
    for rejection in store.take_rejections() {
        emit_note("spec", format!("规格门槛拒收: {rejection}"));
        record_spec_signal(db, sink, &format!("规格门槛：{rejection}"));
        rejections.push(rejection);
    }
    let by_id: HashMap<&str, &NodeExpectation> = expectations
        .iter()
        .map(|node| (node.node_id.as_str(), node))
        .collect();
    let mut accepted = 0usize;
    let mut rejected = 0usize;
    for spec in store.take_specs() {
        if !selected_ids.contains(spec.node_id.trim()) {
            let message = format!(
                "节点「{}」不在本轮范围内（本轮只补 {} 个节点）",
                spec.node_id,
                selected_ids.len()
            );
            rejected += 1;
            emit_note("spec", format!("规格拒收: {message}"));
            record_spec_signal(db, sink, &format!("规格门槛：{message}"));
            rejections.push(message);
            continue;
        }
        match validate_spec(&spec, &by_id, &fetched_source_ids, &term_names) {
            Ok(input) => {
                db.upsert_chapter_spec(domain_id, &input)?;
                accepted += 1;
            }
            Err(message) => {
                rejected += 1;
                emit_note("spec", format!("规格拒收: {message}"));
                record_spec_signal(db, sink, &format!("规格门槛：{message}"));
                rejections.push(message);
            }
        }
    }

    // 覆盖率：本次范围内仍没有规格的节点。
    let covered: HashSet<String> = db
        .list_chapter_specs(domain_id)?
        .into_iter()
        .map(|spec| spec.node_id)
        .collect();
    let missing: Vec<&NodeExpectation> = selected
        .iter()
        .filter(|node| !covered.contains(&node.node_id))
        .collect();
    let missing_node_ids: Vec<String> = missing.iter().map(|node| node.node_id.clone()).collect();
    if !missing.is_empty() {
        let labels: Vec<&str> = missing.iter().take(8).map(|n| n.label.as_str()).collect();
        let detail = format!(
            "分章规格未覆盖 {} 个节点（如 {}）——写作阶段会缺这些章",
            missing.len(),
            labels.join("、")
        );
        emit_note("spec", detail.clone());
        record_spec_signal(db, sink, &detail);
    }
    Ok(SpecOutcome {
        accepted,
        rejected,
        missing: missing.len(),
        missing_node_ids,
        rejections,
        graph_empty: false,
    })
}

/// 图依赖校验 → 可落库输入（拒 = `Err` 说明）。
fn validate_spec(
    spec: &ChapterSpec,
    by_id: &HashMap<&str, &NodeExpectation>,
    fetched_source_ids: &HashSet<String>,
    term_names: &HashSet<String>,
) -> Result<ChapterSpecInput, String> {
    let node_id = spec.node_id.trim();
    let Some(expected) = by_id.get(node_id) else {
        return Err(format!(
            "node_id「{node_id}」不在图谱里（用任务消息给出的 id）"
        ));
    };
    if spec.role != expected.role {
        return Err(format!(
            "节点《{}》的角色应为「{}」（深度 {}），收到「{}」",
            expected.label, expected.role, expected.depth, spec.role
        ));
    }
    if spec.order_index != expected.order_index {
        return Err(format!(
            "节点《{}》的 order_index 应为 {}（阅读序），收到 {}",
            expected.label, expected.order_index, spec.order_index
        ));
    }
    for prereq in &spec.prereqs {
        if !expected.prereqs.contains(prereq) {
            return Err(format!(
                "节点《{}》的前置「{prereq}」不是它的依赖边前置（prereqs 只能照抄任务消息）",
                expected.label
            ));
        }
    }
    for term in &spec.terms {
        if !term_names.contains(term) {
            return Err(format!(
                "节点《{}》的术语「{term}」不在术语表（不能新编）",
                expected.label
            ));
        }
    }
    for evidence in &spec.evidence_ids {
        if !fetched_source_ids.contains(evidence) {
            return Err(format!(
                "节点《{}》的证据来源「{evidence}」未真抓过（evidence_ids 只能引用已抓取的 source）",
                expected.label
            ));
        }
    }
    Ok(ChapterSpecInput {
        node_id: node_id.to_string(),
        role: spec.role.clone(),
        order_index: spec.order_index,
        objectives: spec.objectives.clone(),
        scope_in: spec.scope_in.clone(),
        scope_out: spec.scope_out.clone(),
        prereqs: spec.prereqs.clone(),
        terms: spec.terms.clone(),
        evidence_ids: spec.evidence_ids.clone(),
        length_budget: spec.length_budget.clone(),
        acceptance: spec.acceptance.clone(),
        status: spec.status.clone(),
    })
}

/// 课程修订用：拿库里的图重新算期望值，校验一条规格并返回可落库输入。
///
/// 与 `run_spec_stage` 同一套 `validate_spec`；修订应用层在事务里调它，
/// 看到的是未提交的节点 / 边（同一连接）。
pub(super) fn validate_spec_against_db(
    db: &StateDb,
    domain_id: &str,
    spec: &ChapterSpec,
) -> Result<ChapterSpecInput, String> {
    let expectations = node_expectations(db, domain_id)?;
    let by_id: HashMap<&str, &NodeExpectation> = expectations
        .iter()
        .map(|node| (node.node_id.as_str(), node))
        .collect();
    let fetched_source_ids: HashSet<String> = db
        .list_sources(domain_id)?
        .iter()
        .filter(|s| s.fetched_at.is_some())
        .map(|s| s.id.clone())
        .collect();
    let term_names: HashSet<String> = db
        .list_terms(domain_id)?
        .iter()
        .map(|t| t.term.clone())
        .collect();
    validate_spec(spec, &by_id, &fetched_source_ids, &term_names)
}

/// 图谱期望值：节点（阅读序）+ 各节点的直接前置（依赖边）。
/// 规格门槛信号（拒收与未覆盖都留痕）。
fn record_spec_signal(db: &StateDb, sink: &StageSink<'_>, detail: &str) {
    let seq = sink.event_seq();
    let _ = db.record_signal(
        sink.domain_id,
        "check_error",
        Some("规格门槛"),
        detail,
        Some(&seq),
    );
}
