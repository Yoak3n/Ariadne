//! 线① 的**收尾算总账**（从 run.rs 拆出，职责不同：run.rs 管装配与阶段循环，
//! 这里管一轮跑完后的落账）：熔断留痕、未覆盖清单、抓取门槛留痕、卡片落库、
//! 抓取即持久化、会话收尾与最终报告。

use std::path::Path;
use std::sync::Arc;

use cos::agent::Agent;

use ariadne_agent::domain::{CardStore, EvidenceStore};

use super::budget::{self, Budget, BudgetTracker};
use super::build::flush_cards_and_signals;
use crate::assemble::Assembled;
use crate::db::{GraphInsert, ResearchStepRow, StateDb};
use crate::run::{emit_note, emit_report};

/// 收尾所需的全部输入（打包成一个结构，避免参数清单膨胀）。
pub(super) struct Settle<'a> {
    pub agent: &'a Arc<dyn Agent>,
    pub budget: Budget,
    pub budget_hit: &'a mut Option<String>,
    pub tracker: &'a mut BudgetTracker,
    pub state_db: &'a StateDb,
    pub domain_id: &'a str,
    pub evidence: &'a EvidenceStore,
    pub store: &'a CardStore,
    pub graph_insert: Option<&'a GraphInsert>,
    pub db_path: &'a Path,
    pub uncovered: Vec<ResearchStepRow>,
    pub assembled: &'a Assembled,
}

/// 落账与报告（run.rs 阶段循环结束后调用一次）。
pub(super) async fn settle_run(s: Settle<'_>) -> Result<(), cos::AppError> {
    let Settle {
        agent,
        budget,
        budget_hit,
        tracker,
        state_db,
        domain_id,
        evidence,
        store,
        graph_insert,
        db_path,
        uncovered,
        assembled,
    } = s;

    // 熔断发生过（含检索循环内部的）：把说明补全在交付留痕里。
    if budget_hit.is_none() {
        let tokens = budget::session_tokens(agent.session());
        *budget_hit = budget.breach(tracker.steps(), tracker.elapsed_secs(), tokens);
    }
    if let Some(detail) = &budget_hit {
        let nodes = state_db
            .list_nodes(domain_id)
            .map(|list| list.len())
            .unwrap_or(0);
        let specs = state_db
            .list_chapter_specs(domain_id)
            .map(|list| list.len())
            .unwrap_or(0);
        emit_note(
            "deliver",
            format!(
                "预算熔断（{detail}）：交付部分框架（图谱 {nodes} 节点 / 分章规格 {specs} 条）+ 未覆盖清单"
            ),
        );
    }

    // 未覆盖清单：非 completed 的 step 逐条留痕（降级交付的「未覆盖区域」）
    for step in &uncovered {
        emit_note(
            "deliver",
            format!(
                "未覆盖 step {}（{}）：{}",
                step.seq, step.status, step.question
            ),
        );
    }

    // 抓取门槛留痕：被拒的抓取（HTTP 失败 / 命中反爬页）逐条记行为信号——
    // 否则事后分不清「没抓到」与「压根没抓」（与落卡门槛同一条道理）。
    let fetch_rejections = evidence.rejections();
    for rejection in &fetch_rejections {
        let _ = state_db.record_signal(domain_id, "check_error", Some("抓取门槛"), rejection, None);
    }
    if !fetch_rejections.is_empty() {
        emit_note(
            "assemble",
            format!(
                "抓取门槛留痕 {} 次（已逐条记为行为信号）",
                fetch_rejections.len()
            ),
        );
    }
    emit_note(
        "assemble",
        format!("本轮抓取台账 {} 条（可核验来源）", evidence.len()),
    );

    // 卡片落库 + 拒收留痕 + 用户标记信号。
    // 续跑可能跳过图谱阶段（图已在库）：标签→行 id 从库里兜底，卡片照常挂载。
    let labels_from_db = if graph_insert.is_none() {
        state_db
            .label_ids(domain_id)
            .map_err(cos::AppError::Other)
            .ok()
    } else {
        None
    };
    let label_ids = graph_insert
        .as_ref()
        .map(|g| &g.label_ids)
        .or(labels_from_db.as_ref());
    flush_cards_and_signals(state_db, domain_id, store, label_ids, db_path)?;

    // 抓取即持久化：台账无条件落 source 表（build 被门槛拒收也不丢真抓记录，
    // 「历史已抓」才能跨 run 建立——证据门槛与续跑的验收依据）
    let persisted = state_db
        .persist_fetched_sources(
            domain_id,
            &evidence.list(),
            &chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        )
        .map_err(cos::AppError::Other)?;
    if persisted > 0 {
        emit_note(
            "assemble",
            format!("抓取台账落库 {persisted} 条（本轮真抓，含门槛拒收轮）"),
        );
    }

    let report = assembled.finish().await.map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "收尾完成：会话事件 {} 条，不变量违规 {} 条",
            report.events.len(),
            report.violations.len()
        ),
    );
    if let Some(summary) = state_db
        .plan_summary(domain_id)
        .map_err(cos::AppError::Other)?
    {
        emit_note(
            "report",
            format!(
                "研究计划：完成 {}/{}，受阻 {}，未覆盖 {}",
                summary.completed, summary.total, summary.blocked, summary.uncovered
            ),
        );
    }
    emit_report(state_db, domain_id)
}

/// 证据门槛的「可标【锚定】」清单：本轮抓取台账 ∪ 本领域历史已抓来源。
///
/// 与 `build.rs::check_evidence_gate` 的取数同口径——模型必须**先看见**这份清单
/// 才能引用（它无从得知台账里有什么）；build 的任务消息把它交给模型。
pub(super) fn fetchable_urls(
    db: &StateDb,
    domain_id: &str,
    evidence: &EvidenceStore,
) -> Vec<String> {
    let mut urls: Vec<String> = evidence
        .list()
        .iter()
        .flat_map(|record| record.keys())
        .collect();
    if let Ok(known) = db.fetched_source_urls(domain_id) {
        urls.extend(known);
    }
    urls.sort();
    urls.dedup();
    urls
}
