//! 线① 的「检索执行」有界循环（P2）：取第一个未完成 step → 一轮 → `close_step` 收尾。
//!
//! 恢复语义：路由只有「第一个未完成 step」——**唯一实现在 [`StateDb::first_unfinished_step`]**
//! （`pending` / `running` 都算未完成，中断时正在跑的 step 会被重新拾起）；已完成步不重做。
//!
//! **一步一会话**：每步开一个独立 agent（`investigate-step-NN.jsonl`），步与步之间只靠
//! `research_step.execution_res` 和计划状态交接——不把上一批抓取原文背进下一步的上下文。
//!
//! 进度保障：一步连续 [`MAX_STEP_ATTEMPTS`] 轮未收束即记 `blocked`——循环必然有界，
//! 不依赖模型自觉。

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use cos::{run_turn, UserMessage};

use ariadne_agent::domain::PlanStore;

use super::budget::{self, Budget, BudgetTracker};
use super::references::ReferenceEntry;
use super::stage_agent::AgentOpener;
use super::turn::StageSink;
use crate::db::{ResearchPlanRow, ResearchStepRow, StateDb};
use crate::run::Stage;
use crate::run::{brief, emit_note};

/// 一步最多尝试轮数（初次 + 1 次重试）；超过即记 `blocked`。
pub(super) const MAX_STEP_ATTEMPTS: u32 = 2;

/// 检索阶段的固定前缀（任务消息层；`stage_task` 与逐 step 消息共用）。
pub(super) const PREAMBLE: &str = "执行【检索】阶段（有界循环）：按计划逐条处理子问题；\
每轮只处理当前 step。**先看用户参考资料是否已覆盖本步**（有的话用 read_file 读材料，\
能回答就不要再联网找同类内容）；材料没有覆盖的部分再用 web_search 找来源、fetch_source 真抓\
（有这些工具时）。多页/整站材料可用 crawl 批量取材（不进台账，引用前仍须逐条 fetch_source），\
收尾时必须调用 close_step。没有检索工具时（未配置检索后端）：材料覆盖不了的 step 标 blocked 并写明原因。";

/// 计划执行产物（未覆盖清单进交付留痕）。
pub(super) struct InvestigateOutcome {
    /// 完成数。
    pub(super) completed: usize,
    /// 受阻数。
    pub(super) blocked: usize,
    /// 未覆盖清单（非 `completed` 的步骤）。
    pub(super) uncovered: Vec<ResearchStepRow>,
}

/// 检索执行的全部输入（打包成结构体：参数清单不再膨胀）。
pub(super) struct Investigate<'a> {
    /// 一步一会话的 agent 工厂。
    pub agents: &'a dyn AgentOpener,
    /// 状态库。
    pub db: &'a StateDb,
    /// 领域行 id。
    pub domain_id: &'a str,
    /// 取消标志。
    pub cancel: Option<Arc<AtomicBool>>,
    /// 当前研究计划。
    pub plan: &'a ResearchPlanRow,
    /// `close_step` 收集器。
    pub store: &'a PlanStore,
    /// 软上限（调用方传 `Budget::investigate()`）。
    pub budget: &'a Budget,
    /// 用户参考资料。
    pub references: &'a [ReferenceEntry],
    /// 澄清后的学习需求。
    pub brief: &'a str,
    /// 用户框架摘要（只取首行计数，避免每步重复长文）。
    pub framework: &'a str,
}

/// 跑完整个计划：逐 step 一轮、一步一个会话，收 `close_step` 结果并落库。
///
/// `budget` 是**软上限**（调用方传 [`Budget::investigate`]：留 15% 给合成阶段）：
/// 每轮开始前检查，到顶就把未完成 step 全部记 `blocked`（原因写清）并收束。
pub(super) async fn run_investigate(
    input: Investigate<'_>,
    tracker: &mut BudgetTracker,
) -> Result<InvestigateOutcome, String> {
    let Investigate {
        agents,
        db,
        domain_id,
        cancel,
        plan,
        store,
        budget,
        references,
        brief: brief_text,
        framework,
    } = input;
    let mut attempts: HashMap<String, u32> = HashMap::new();
    loop {
        if let Some(detail) =
            budget.breach(tracker.steps(), tracker.elapsed_secs(), tracker.tokens())
        {
            let blocked = db.block_unfinished_steps(&plan.id, &format!("预算熔断：{detail}"))?;
            emit_note(
                "investigate",
                format!("预算熔断（{detail}）：未完成的 {blocked} 个 step 记为 blocked"),
            );
            break;
        }
        // 整份步骤表给任务消息做「计划状态背诵」；「当前 step」走唯一的续跑路由。
        let steps = db.list_steps(&plan.id)?;
        let Some(current) = db.first_unfinished_step(&plan.id)? else {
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

        // 一步一会话：上一步的抓取原文不进这一步的上下文。
        let label = format!("investigate-step-{:02}", current.seq);
        let step_agent = agents.open(Stage::Investigate, &label).await?;
        let sink = StageSink {
            db,
            domain_id,
            session_id: step_agent.session_id(),
            session: step_agent.agent().session(),
            cancel: cancel.clone(),
        };

        db.mark_step_running(&current.id)?;
        // 告诉工具层「当前 step 是哪一个」——close_step 只收它，抄错 id 当场打回。
        store.set_current_step(&current.id);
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
            step_agent.agent(),
            UserMessage::new(step_task(
                &current, &steps, attempt, references, brief_text, framework,
            )),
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

        // close_step 门槛拒收（含抄错 step id）→ 行为信号；模型下一轮能看到工具错误。
        for rejection in store.take_rejections() {
            emit_note("investigate", format!("计划门槛拒收: {rejection}"));
            let seq = sink.event_seq();
            let _ = db.record_signal(
                domain_id,
                "check_error",
                Some("计划门槛"),
                &rejection,
                Some(&seq),
            );
        }

        let mut close_error: Option<String> = None;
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
                    let seq = sink.event_seq();
                    let _ = db.record_signal(
                        domain_id,
                        "check_error",
                        Some("计划门槛"),
                        &detail,
                        Some(&seq),
                    );
                }
                Err(error) => close_error = Some(error),
            }
        }

        // 本步会话无论成败都落盘（失败留痕，续跑看得到）；token 先记进全程口径。
        tracker.add_tokens(budget::session_tokens(step_agent.agent().session()));
        step_agent.finish().await?;
        if let Some(error) = close_error {
            return Err(error);
        }
    }

    store.clear_current_step();
    let steps = db.list_steps(&plan.id)?;
    let completed = steps.iter().filter(|s| s.status == "completed").count();
    let blocked = steps.iter().filter(|s| s.status == "blocked").count();
    // 未覆盖清单也走 db 那份（口径与「第一个未完成」同一处定义）
    let uncovered = db.uncovered_steps(&plan.id)?;
    Ok(InvestigateOutcome {
        completed,
        blocked,
        uncovered,
    })
}

/// 逐 step 的任务消息（任务消息层：硬清单在这里，不写进 system 段）。
///
/// 含**计划状态背诵**（哪些已完成 / 当前是哪个 / 哪些待办）——零成本的抗漂移手段。
fn step_task(
    current: &ResearchStepRow,
    steps: &[ResearchStepRow],
    attempt: u32,
    references: &[ReferenceEntry],
    brief: &str,
    framework: &str,
) -> String {
    let mut text = format!(
        "{PREAMBLE}\n\n当前 step（id={}，第 {attempt} 次尝试）：\n▶ [{}] {}",
        current.id, current.seq, current.question
    );
    if let Some(hint) = &current.search_hint {
        text.push_str(&format!("\n检索提示：{hint}"));
    }
    if !brief.trim().is_empty() {
        text.push_str("\n\n## 学习需求澄清（用户已确认）\n");
        text.push_str(brief.trim());
    }
    if let Some(head) = framework.lines().find(|line| !line.trim().is_empty()) {
        text.push_str("\n\n");
        text.push_str(head.trim());
        text.push_str("（只做取材，不改用户框架）");
    }
    let study = super::references::study_block(references);
    if !study.is_empty() {
        text.push('\n');
        text.push_str(&study);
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
