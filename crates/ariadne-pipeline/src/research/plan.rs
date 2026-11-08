//! 线① 的「计划」出口（P2 计划即状态）：`submit_plan` 收集 → 研究计划落库。
//!
//! 与 [`super::build`] 平级：阶段产出的 flush 都住在编排层（工具只收集，不摸库）。
//! 恢复语义：计划落库后，「取第一个未完成 step」即可续跑（见 [`super::investigate`]）。

use std::sync::Arc;

use cos::agent::Agent;
use cos::{run_turn, UserMessage};

use ariadne_agent::domain::PlanStore;

use super::references::ReferenceEntry;
use super::turn::{run_stage_once, StageContext, StageSink};
use crate::db::{PlanInsert, StateDb};
use crate::run::emit_note;
use crate::run::Stage;

/// 研究计划阶段：一轮产出计划 → flush；未提交时催一次（再不行就放弃并留痕）。
pub(super) async fn run_plan_stage(
    agent: &Arc<dyn Agent>,
    store: &PlanStore,
    sink: &StageSink<'_>,
    domain: &str,
    workspace: &str,
    references: &[ReferenceEntry],
) -> Option<PlanInsert> {
    run_stage_once(
        agent,
        sink,
        Stage::Plan,
        &[],
        &StageContext {
            domain,
            workspace,
            references,
        },
        "",
    )
    .await;
    let seq = sink.event_seq();
    let mut insert = flush_plan(sink.db, sink.domain_id, store, &seq);
    if insert.is_none() {
        emit_note(
            "plan",
            "未收到可用计划（submit_plan 未提交或未过门槛），催促重试一次",
        );
        let _ = run_turn(
            agent,
            UserMessage::new(
                "请现在用 submit_plan 提交研究计划：3–12 条覆盖型子问题，一次提交全部（数组序 = 执行序）。",
            ),
            sink.cancel.as_ref(),
        )
        .await;
        let seq = sink.event_seq();
        insert = flush_plan(sink.db, sink.domain_id, store, &seq);
    }
    if insert.is_none() {
        emit_note(
            "plan",
            "计划阶段未产出计划：检索执行阶段将无事可做（检查模型是否正确调用了 submit_plan）",
        );
    }
    insert
}

/// flush：拒收留痕（逐条记行为信号）+ 提交的计划落库。
pub(super) fn flush_plan(
    db: &StateDb,
    domain_id: &str,
    store: &PlanStore,
    event_seq: &str,
) -> Option<PlanInsert> {
    for rejection in store.take_rejections() {
        emit_note("plan", format!("计划门槛拒收: {rejection}"));
        let seq = Some(event_seq);
        let _ = db.record_signal(domain_id, "check_error", Some("计划门槛"), &rejection, seq);
    }
    let submission = store.take_submission()?;
    let steps: Vec<(String, Option<String>)> = submission
        .steps
        .iter()
        .map(|step| {
            let hint = match (&step.search_hint, &step.target_grade) {
                (None, None) => None,
                (Some(hint), None) => Some(hint.clone()),
                (None, Some(grade)) => Some(format!("目标等级：{grade}")),
                (Some(hint), Some(grade)) => Some(format!("{hint}（目标等级：{grade}）")),
            };
            (step.question.trim().to_string(), hint)
        })
        .collect();
    match db.insert_plan_with_steps(domain_id, &steps) {
        Ok(insert) => {
            emit_note(
                "plan",
                format!(
                    "研究计划落库：{} 条子问题（{}）",
                    insert.step_count, insert.plan_id
                ),
            );
            Some(insert)
        }
        Err(error) => {
            emit_note("plan", format!("计划落库失败: {error}"));
            None
        }
    }
}
