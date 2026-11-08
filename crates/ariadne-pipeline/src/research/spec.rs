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

use super::turn::StageSink;
use crate::db::{ChapterSpecInput, StateDb};
use crate::run::emit_note;

/// 分章规格阶段的固定前缀（任务消息层；`stage_task` 与带图谱摘要的任务共用）。
pub(super) const PREAMBLE: &str = "执行【分章规格】阶段：为图谱每个节点产出分章规格——\
写作阶段按阅读序逐条取规格起稿，不需要重新决定「讲什么」。字段纪律见本阶段提示词段；\
任务消息逐节点给出角色 / 阅读序 / 前置与可引用的来源、术语。";

/// 节点的期望值（由图谱重算，用于校验提交的规格）。
struct NodeExpectation {
    /// 节点行 id。
    node_id: String,
    /// 节点名。
    label: String,
    /// 重算深度。
    depth: i64,
    /// 角色（按深度推出）。
    role: &'static str,
    /// 阅读序位置（0 起）。
    order_index: i64,
    /// 直接前置节点行 id（来自依赖边）。
    prereqs: Vec<String>,
    /// 本节材料锚点（标题, 源内定位）——教材模式让规格对着材料位置写。
    materials: Vec<(String, Option<String>)>,
}

impl NodeExpectation {
    /// 深度 → 角色（1=章 / 2=节 / 3 及更深=条目；第 4 层不新增角色）。
    fn role_of(depth: i64) -> &'static str {
        match depth {
            1 => "章",
            2 => "节",
            _ => "条目",
        }
    }
}

/// 阶段产物（编排层汇总留痕）。
pub(super) struct SpecOutcome {
    /// 本轮落库条数。
    pub(super) accepted: usize,
    /// 拒收条数（图依赖校验）。
    pub(super) rejected: usize,
    /// 未覆盖节点数（全部 live 节点里没有规格的）。
    pub(super) missing: usize,
    /// 图谱为空（构建阶段未落库）——规格阶段没有输入，不算成功。
    pub(super) graph_empty: bool,
}

/// 跑分章规格阶段：图谱摘要 → 一轮 → 图依赖校验 → 幂等落库 → 覆盖率。
pub(super) async fn run_spec_stage(
    agent: &Arc<dyn Agent>,
    db: &StateDb,
    domain_id: &str,
    store: &ChapterSpecStore,
    sink: &StageSink<'_>,
    domain: &str,
) -> Result<SpecOutcome, String> {
    let expectations = node_expectations(db, domain_id)?;
    if expectations.is_empty() {
        emit_note("spec", "图谱为空（构建阶段未落库）：分章规格未产出");
        return Ok(SpecOutcome {
            accepted: 0,
            rejected: 0,
            missing: 0,
            graph_empty: true,
        });
    }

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

    let task = spec_task(
        &expectations,
        &sources_material(&sources),
        &term_names,
        domain,
    );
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
    for rejection in store.take_rejections() {
        emit_note("spec", format!("规格门槛拒收: {rejection}"));
        record_spec_signal(db, sink, &format!("规格门槛：{rejection}"));
    }
    let by_id: HashMap<&str, &NodeExpectation> = expectations
        .iter()
        .map(|node| (node.node_id.as_str(), node))
        .collect();
    let mut accepted = 0usize;
    let mut rejected = 0usize;
    for spec in store.take_specs() {
        match validate_spec(&spec, &by_id, &fetched_source_ids, &term_names) {
            Ok(input) => {
                db.upsert_chapter_spec(domain_id, &input)?;
                accepted += 1;
            }
            Err(message) => {
                rejected += 1;
                emit_note("spec", format!("规格拒收: {message}"));
                record_spec_signal(db, sink, &format!("规格门槛：{message}"));
            }
        }
    }

    // 覆盖率：全部 live 节点里没有规格的（含历史未覆盖；续跑重刷同一检查）。
    let covered: HashSet<String> = db
        .list_chapter_specs(domain_id)?
        .into_iter()
        .map(|spec| spec.node_id)
        .collect();
    let missing: Vec<&NodeExpectation> = expectations
        .iter()
        .filter(|node| !covered.contains(&node.node_id))
        .collect();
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
fn node_expectations(db: &StateDb, domain_id: &str) -> Result<Vec<NodeExpectation>, String> {
    let nodes = db.list_nodes(domain_id)?;
    let mut prereqs_of: HashMap<String, Vec<String>> = HashMap::new();
    for edge in db.list_edges(domain_id)? {
        if edge.kind == "prereq" {
            prereqs_of.entry(edge.suc_id).or_default().push(edge.pre_id);
        }
    }
    let mut out = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        let materials = db
            .materials_of_node(&node.id)?
            .into_iter()
            .map(|material| (material.title, material.locator))
            .collect();
        out.push(NodeExpectation {
            node_id: node.id.clone(),
            label: node.label.clone(),
            depth: node.depth,
            role: NodeExpectation::role_of(node.depth),
            order_index: index as i64,
            prereqs: prereqs_of.get(&node.id).cloned().unwrap_or_default(),
            materials,
        });
    }
    Ok(out)
}

/// 来源摘要行（id + 等级 + 是否可引用 + 引入方式）——evidence_ids 的白名单。
struct SourceMaterial {
    id: String,
    grade: String,
    fetched: bool,
    imported_by: String,
}

fn sources_material(sources: &[crate::db::SourceRow]) -> Vec<SourceMaterial> {
    sources
        .iter()
        .map(|s| SourceMaterial {
            id: s.id.clone(),
            grade: s.grade.clone(),
            fetched: s.fetched_at.is_some(),
            imported_by: s.imported_by.clone(),
        })
        .collect()
}

/// 组任务消息：逐节点摘要 + 来源/术语白名单 + 自查纪律。
fn spec_task(
    expectations: &[NodeExpectation],
    sources: &[SourceMaterial],
    term_names: &HashSet<String>,
    domain: &str,
) -> String {
    let mut text = format!(
        "{PREAMBLE}\n\n领域：{domain}。节点清单（序号 = order_index，角色已按深度给出）：\n"
    );
    for node in expectations {
        let prereqs = if node.prereqs.is_empty() {
            "无".to_string()
        } else {
            node.prereqs.join("、")
        };
        text.push_str(&format!(
            "[{}] {} id={} 《{}》 前置：{}\n",
            node.order_index, node.role, node.node_id, node.label, prereqs
        ));
        if !node.materials.is_empty() {
            let list = node
                .materials
                .iter()
                .map(|(title, locator)| match locator {
                    Some(locator) => format!("《{title}》{locator}"),
                    None => format!("《{title}》未标定位"),
                })
                .collect::<Vec<_>>()
                .join("、");
            text.push_str(&format!("    材料：{list}\n"));
        }
    }
    text.push_str("\n来源清单（evidence_ids 只能引用「已抓取」的 id）：\n");
    if sources.is_empty() {
        text.push_str("（空——本轮没有任何来源，evidence_ids 一律留空）\n");
    } else {
        for source in sources {
            let state = if !source.fetched {
                "未抓取（不可引用）"
            } else if source.imported_by == "user" {
                "用户资料（可引用）"
            } else {
                "已抓取"
            };
            text.push_str(&format!("{} [{}] {}\n", source.id, source.grade, state));
        }
    }
    let mut terms: Vec<&String> = term_names.iter().collect();
    terms.sort();
    text.push_str(&format!(
        "\n术语表（terms 只能引用这些名字）：{}\n",
        if terms.is_empty() {
            "（空——terms 一律留空）".to_string()
        } else {
            terms
                .iter()
                .map(|t| t.as_str())
                .collect::<Vec<_>>()
                .join("、")
        }
    ));
    text.push_str(
        "\n要求：为**上面每个节点**提交一条规格（可批量多次调用）。objectives 可验证、\
         acceptance 是检查项、scope_out 写边界；prereqs 照抄、terms/evidence_ids 只从白名单取。\
         全部节点覆盖完再收尾。",
    );
    text
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_task_lists_material_locators() {
        let expectations = vec![NodeExpectation {
            node_id: "nod_1".into(),
            label: "进程".into(),
            depth: 2,
            role: "节",
            order_index: 0,
            prereqs: Vec::new(),
            materials: vec![("xv6 book".into(), Some("第 3 章".into()))],
        }];
        let text = spec_task(&expectations, &[], &HashSet::new(), "xv6");
        assert!(
            text.contains("材料：《xv6 book》第 3 章"),
            "规格任务要带材料位置，实际：{text}"
        );
    }
}
