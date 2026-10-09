//! 线① 的「检索执行」有界循环（P2）：取第一个未完成 step → 一轮 → `close_step` 收尾。
//!
//! 恢复语义：路由只有「第一个未完成 step」（`pending` / `running`）——已完成步不重做；
//! `running` 也算未完成（中断时正在跑的 step 会被重新拾起）。
//!
//! 进度保障：一步连续 [`MAX_STEP_ATTEMPTS`] 轮未收束即记 `blocked`——循环必然有界，
//! 不依赖模型自觉。

use std::collections::HashMap;
use std::sync::Arc;

use cos::agent::Agent;
use cos::{run_turn, UserMessage};

use ariadne_agent::domain::PlanStore;

use super::budget::{self, Budget, BudgetTracker};
use super::turn::StageSink;
use crate::db::{ResearchPlanRow, ResearchStepRow};
use crate::output::{brief, emit_note, session_seq};

/// 一步最多尝试轮数（初次 + 1 次重试）；超过即记 `blocked`。
pub(super) const MAX_STEP_ATTEMPTS: u32 = 2;

/// 检索阶段的固定前缀（任务消息层；`stage_task` 与逐 step 消息共用）。
pub(super) const PREAMBLE: &str = "执行【检索】阶段（有界循环）：按计划逐条处理子问题；\
每轮只处理当前 step——用 web_search 找来源、fetch_source 真抓（有这些工具时），\
收尾时必须调用 close_step。没有检索工具时（未配置检索后端）：把当前 step 标 blocked 并写明原因。";

/// 计划执行产物（未覆盖清单进交付留痕）。
pub(super) struct InvestigateOutcome {
    /// 完成数。
    pub(super) completed: usize,
    /// 受阻数。
    pub(super) blocked: usize,
    /// 未覆盖清单（非 `completed` 的步骤）。
    pub(super) uncovered: Vec<ResearchStepRow>,
}

/// 跑完整个计划：逐 step 一轮，收 `close_step` 结果并落库。
///
/// `budget` 是**软上限**（调用方传 [`Budget::investigate`]：留 15% 给合成阶段）：
/// 每轮开始前检查，到顶就把未完成 step 全部记 `blocked`（原因写清）并收束。
pub(super) async fn run_investigate(
    agent: &Arc<dyn Agent>,
    sink: &StageSink<'_>,
    plan: &ResearchPlanRow,
    store: &PlanStore,
    budget: &Budget,
    tracker: &mut BudgetTracker,
) -> Result<InvestigateOutcome, String> {
    let db = sink.db;
    let mut attempts: HashMap<String, u32> = HashMap::new();
    loop {
        let tokens = budget::session_tokens(agent.session());
        if let Some(detail) = budget.breach(tracker.steps(), tracker.elapsed_secs(), tokens) {
            let blocked = db.block_unfinished_steps(&plan.id, &format!("预算熔断：{detail}"))?;
            emit_note(
                "investigate",
                format!("预算熔断（{detail}）：未完成的 {blocked} 个 step 记为 blocked"),
            );
            break;
        }
        let steps = db.list_steps(&plan.id)?;
        let Some(current) = steps
            .iter()
            .find(|step| step.status == "pending" || step.status == "running")
            .cloned()
        else {
            break;
        };
        let attempt = {
            let entry = attempts.entry(current.id.clone()).or_insert(0);
            *entry += 1;
            *entry
        };
        if attempt > MAX_STEP_ATTEMPTS {
            db.close_step(
                &current.id,
                "blocked",
                &format!("连续 {MAX_STEP_ATTEMPTS} 轮未收束（模型未调用 close_step）"),
            )?;
            emit_note(
                "investigate",
                format!("step {} 记为 blocked（未收束，不再重试）", current.seq),
            );
            continue;
        }

        db.mark_step_running(&current.id)?;
        emit_note(
            "investigate",
            format!(
                "step {}/{}：{}（第 {attempt} 次尝试）",
                current.seq,
                steps.len(),
                brief(&current.question, 70)
            ),
        );
        let summary = run_turn(
            agent,
            UserMessage::new(step_task(&current, &steps, attempt)),
            sink.cancel.as_ref(),
        )
        .await;
        tracker.count_step();
        if let Some(error) = &summary.error {
            emit_note(
                "investigate",
                format!("step {} 模型调用失败: {error}", current.seq),
            );
        }

        for close in store.take_closes() {
            match db.close_step(&close.step_id, &close.status, &close.result) {
                Ok(true) => emit_note(
                    "investigate",
                    format!("step {} → {}（已落库）", close.step_id, close.status),
                ),
                Ok(false) => {
                    let detail = format!(
                        "close_step 引用了计划外的 step：{}（已忽略）",
                        close.step_id
                    );
                    emit_note("investigate", detail.clone());
                    let seq = session_seq(sink.session_path);
                    let _ = db.record_signal(
                        sink.domain_id,
                        "check_error",
                        Some("计划门槛"),
                        &detail,
                        seq.as_deref(),
                    );
                }
                Err(error) => return Err(error),
            }
        }
    }

    let steps = db.list_steps(&plan.id)?;
    let completed = steps.iter().filter(|s| s.status == "completed").count();
    let blocked = steps.iter().filter(|s| s.status == "blocked").count();
    let uncovered: Vec<ResearchStepRow> = steps
        .into_iter()
        .filter(|s| s.status != "completed")
        .collect();
    Ok(InvestigateOutcome {
        completed,
        blocked,
        uncovered,
    })
}

/// 逐 step 的任务消息（任务消息层：硬清单在这里，不写进 system 段）。
///
/// 含**计划状态背诵**（哪些已完成 / 当前是哪个 / 哪些待办）——零成本的抗漂移手段。
fn step_task(current: &ResearchStepRow, steps: &[ResearchStepRow], attempt: u32) -> String {
    let mut text = format!(
        "{PREAMBLE}\n\n当前 step（id={}，第 {attempt} 次尝试）：\n▶ [{}] {}",
        current.id, current.seq, current.question
    );
    if let Some(hint) = &current.search_hint {
        text.push_str(&format!("\n检索提示：{hint}"));
    }
    text.push_str("\n\n计划状态：\n");
    for step in steps {
        let mark = if step.id == current.id {
            "▶"
        } else {
            match step.status.as_str() {
                "completed" => "✅",
                "blocked" => "⛔",
                _ => "○",
            }
        };
        text.push_str(&format!("{mark} [{}] {}\n", step.seq, step.question));
    }
    if attempt > 1 {
        text.push_str(
            "\n上一轮没有收到你的 close_step 收尾——本轮**务必**调用 close_step(step_id, status, result)。\n",
        );
    }
    text.push_str(&format!(
        "\n收尾：close_step(step_id=\"{}\", status=\"completed\"|\"blocked\", result=关键事实 + 来源 URL / 受阻原因)。",
        current.id
    ));
    text
}
