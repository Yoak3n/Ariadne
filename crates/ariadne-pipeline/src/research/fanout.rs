//! 线① 的 fan-out（P5 切片一）：coverage 型取材下发给**受控子 agent**。
//!
//! docs 口径：`docs/research-agents.md` §6.7（要做时的形状——独立 root 装配、
//! 工具面隔离、产出写文件只回传引用、并发保守 2–5）+ `docs/research/05` §3 方案 2
//! （父 agent 经自定义工具派发，每子 agent 一次独立装配）。
//!
//! scope 父子接线（handoff §5.8 ★）在这里真实发生：
//! 每个子 agent 装配后经能力层 [`ParentScope`] 绑 `bind_scope_parent("agent:<child>", "agent:<parent>")`
//! 并挂父介入监听器——父经 `agent/pre-step` 上游 waterfall 拒收超预算 step；
//! 子之间互不感知（各自独立 root / registry）。
//!
//! 交付口径：子的回复（已截断到蒸馏预算）回传父模型；完整内容在子会话日志里，
//! 抓取台账逐条并入父台账，`source` 表 flush 才能盖到 content_hash。
//! 迷你评测集属 P5 收尾切片（先固定单 agent 基线，本切片不含）。

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use ariadne_agent::domain::EvidenceStore;
use ariadne_agent::driver::scope::ParentScope;
use ariadne_agent::tools::web::search::SearchConfig;
use ariadne_agent::tools::web::Renderer;
use ariadne_agent::RunSignal;
use cos::agent::{PreStepDecision, PreStepPayload};
use cos::core::Context;
use cos::llm::LlmAdapter;
use cos::session::{AbortCause, ToolError};
use cos::tools::{Tool, ToolOutcome, ToolRun};
use cos::{run_turn, UserMessage};
use tokio::sync::Semaphore;

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::run::emit_note;

/// 并发子 agent 上限（docs 05：并发 2–5 保守起步 → 缺省 4）；一次调用最多派这么多。
pub(super) const MAX_CONCURRENT: usize = 4;

/// 子 agent 单 turn token 上限（父 16384，子走蒸馏口径减半再减半）。
const CHILD_MAX_TOKENS: u32 = 8192;

/// 父取消后等子 agent 收敛的窗口（父驱动器的宽限比它长，保证本工具能先返回）。
const CHILD_CANCEL_GRACE: std::time::Duration = std::time::Duration::from_millis(1200);

/// 子 agent 预算：步数上限（经父介入面拒收）+ 回复字符上限（蒸馏口径）。
#[derive(Debug, Clone, Copy)]
pub(super) struct ChildBudget {
    /// 单 turn 步数上限：工具轮推进到新 step 超限即被父监听器拒收（turn 收束 Blocked）。
    pub max_steps: u32,
    /// 回传父模型的单子回复字符上限（超出部分截断，完整内容在子会话日志）。
    pub reply_chars: usize,
}

impl Default for ChildBudget {
    fn default() -> Self {
        Self {
            max_steps: 12,
            reply_chars: 1600,
        }
    }
}

/// fan-out 的不可变接线（工具实例共享）。
pub(super) struct FanoutSetup {
    /// 父 agent id（scope key = `agent:<id>`；必须与父 agent 的 session_id 一致）。
    pub parent_agent_id: String,
    /// 研究工作区根（run.rs 已建）。
    pub workspace: std::path::PathBuf,
    /// fs 工具的根（有课程目录时是课程目录；否则与 `workspace` 相同）。
    pub fs_root: std::path::PathBuf,
    /// 检索后端（`None` = 子不挂 web_search，只 fetch 给定 URL）。
    pub search: Option<SearchConfig>,
    /// 无头浏览器渲染器（`None` = 纯 HTTP）。与父**共享同一个实例**——
    /// 一次 run 一个浏览器进程，子探测不再各起一个。
    pub renderer: Option<Renderer>,
    /// 父台账：子各自台账在回收时被并入这里，flush 才能盖到 source 表。
    pub evidence: Arc<EvidenceStore>,
    /// 子 agent 的 LLM 适配器（与父同一实例即可，流式无状态）。
    pub adapter: Arc<dyn LlmAdapter>,
    /// 模型名。
    pub model: String,
    /// 子预算。
    pub budget: ChildBudget,
}

/// `spawn_research` 工具：父 agent 在 coverage 型取材时的受控派发口。
pub(super) struct SpawnResearchTool {
    setup: Arc<FanoutSetup>,
    /// 派发批次号（子 agent id 与会话日志的命名成分）。
    batch: AtomicUsize,
}

impl SpawnResearchTool {
    /// 以接线建工具（一次投入，多批复用）。
    pub(super) fn new(setup: FanoutSetup) -> Self {
        Self {
            setup: Arc::new(setup),
            batch: AtomicUsize::new(0),
        }
    }
}

/// 子探测的产出（回传父模型的最小面；完整内容只给引用）。
pub(super) struct ChildOutcome {
    /// 用于保序的序号（1 起）。
    order: usize,
    /// 子 agent id。
    id: String,
    /// 派发给它的话题。
    topic: String,
    /// 终态。
    status: ChildStatus,
    /// 蒸馏回复（截断后）。
    reply: String,
    /// 实际步数。
    turns: u32,
    /// 子台账条数（已并入父台账）。
    fetched: usize,
    /// 抓取被拒条数（子台账留痕，不上信号）。
    rejected: usize,
}

/// 子探测终态。
pub(super) enum ChildStatus {
    /// 正常回复。
    Ok,
    /// 步数预算被父介入面拒收（回复可能不完整）。
    Blocked,
    /// 父级取消（`AbortCause::Parent` 已传给子）。
    Cancelled,
    /// 模型调用失败。
    Error,
}

impl std::fmt::Display for ChildStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChildStatus::Ok => f.write_str("ok"),
            ChildStatus::Blocked => f.write_str("blocked（步数预算，父介入面拒收）"),
            ChildStatus::Cancelled => f.write_str("cancelled（父级取消）"),
            ChildStatus::Error => f.write_str("error"),
        }
    }
}

/// 子任务文本（「先自查再交正文」口径的任务消息层）。
pub(super) fn child_task_text(topic: &str, brief: &str, reply_chars: usize) -> String {
    format!(
        "主题：{topic}\n任务简报：{brief}\n\n执行纪律（覆盖型探测任务）：\n\
- 只做调查与取证，不写卡片（没有 write_card）：结论直接写进你的最终回复。\n\
- 引用的每个 URL 都先用 fetch_source 真抓；抓不到 / 命中反爬页的不要声称看过，\n  换来源或明说「抓取失败」。\n\
- 最终回复 ≤{reply_chars} 字符：先给一句话结论，再列关键事实（每条带来源 URL），\n  最后列不确定点。没有把握的结论一律标「推断」。\n\
- 不做框架与结构设计（那是父 agent 的职责）；你的任务只有本题的取材与核验。"
    )
}

/// 解析 `{"tasks":[{topic, brief}]}`；结构性错误整体报错（模型自行纠正）。
pub(super) fn parse_tasks(value: &serde_json::Value) -> Result<Vec<(String, String)>, String> {
    let Some(list) = value.get("tasks").and_then(|t| t.as_array()) else {
        return Err("参数形状应为 {\"tasks\":[{\"topic\":\"…\",\"brief\":\"…\"}]}".to_string());
    };
    if list.is_empty() {
        return Err(
            "tasks 至少 1 条；单条取材请直接用 web_search / fetch_source，不要派子探测".to_string(),
        );
    }
    if list.len() > MAX_CONCURRENT {
        return Err(format!(
            "一次最多派 {MAX_CONCURRENT} 个子任务（并发保守口径；需要更多请分多次调用）"
        ));
    }
    list.iter()
        .map(|item| {
            let topic = item
                .get("topic")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "每条 task 都要有非空的 topic".to_string())?;
            let brief = item
                .get("brief")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("topic「{topic}」缺少非空的 brief"))?;
            Ok((topic.to_string(), brief.to_string()))
        })
        .collect()
}

impl Tool for SpawnResearchTool {
    fn name(&self) -> &'static str {
        "spawn_research"
    }

    fn description(&self) -> &'static str {
        "覆盖率型取材的子探测（fan-out）：把一批子题（至多 4 条）并行派发给独立的探测 \
agent，每个子 agent 自己检索 / 抓来源 / 回答，抓取记录并入来源台账。\
使用纪律：一个子题 = 一条 task，brief 要具体（答什么、怎么核实）；\
不要把框架设计 / 结构决策放进 tasks（那是你的职责）；\
需要串行依赖结论的不要派发。返回每子的状态与蒸馏简报（完整内容在子会话日志）。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "tasks": {
                    "type": "array",
                    "description": format!("子任务列表（1–{MAX_CONCURRENT} 条）"),
                    "items": {
                        "type": "object",
                        "properties": {
                            "topic": { "type": "string", "description": "子题名（如「async/await 与任务调度」）" },
                            "brief": { "type": "string", "description": "一句话调查简报：要回答什么、怎么核实" }
                        },
                        "required": ["topic", "brief"]
                    }
                }
            },
            "required": ["tasks"]
        })
    }

    fn execute(
        &self,
        ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let setup = self.setup.clone();
        let batch = self.batch.fetch_add(1, Ordering::SeqCst) as u32 + 1;
        let reply_chars = setup.budget.reply_chars;
        let arguments = run.arguments.clone();
        // 父取消信号（驱动器在每条运行轮提供）：拿不到就是没有取消渠道（单测等）。
        let signal = ctx.get::<RunSignal>().ok().map(|signal| (*signal).clone());
        Box::pin(async move {
            let tasks = match parse_tasks(&arguments) {
                Ok(tasks) => tasks,
                Err(message) => {
                    return Ok(ToolOutcome::error(
                        message,
                        ToolError {
                            name: "spawn_research".into(),
                            code: "BAD_TASKS".into(),
                        },
                    ))
                }
            };
            emit_note(
                "fanout",
                format!(
                    "批次 {batch}：派发 {} 个子探测（并发 ≤{MAX_CONCURRENT}）",
                    tasks.len()
                ),
            );
            let outcomes = dispatch(setup, batch, tasks, signal).await;
            Ok(ToolOutcome::ok(compose(&outcomes, reply_chars)))
        })
    }
}

/// 按 [`MAX_CONCURRENT`] 并发的子探测调度（保序回收集）。
///
/// 父取消后**不再开新的子**（已开出的由各自的 `run_one` 协作收束）。
async fn dispatch(
    setup: Arc<FanoutSetup>,
    batch: u32,
    tasks: Vec<(String, String)>,
    signal: Option<RunSignal>,
) -> Vec<ChildOutcome> {
    let permits = Arc::new(Semaphore::new(MAX_CONCURRENT));
    let mut set = tokio::task::JoinSet::new();
    let total = tasks.len();
    for (idx, (topic, brief)) in tasks.into_iter().enumerate() {
        if signal.as_ref().is_some_and(|signal| signal.is_cancelled()) {
            emit_note(
                "fanout",
                format!("父级已取消：剩余 {} 个子探测不再派发", total - idx),
            );
            break;
        }
        let permit = permits.clone().acquire_owned().await.expect("信号量存活");
        let setup = setup.clone();
        let signal = signal.clone();
        set.spawn(async move {
            let _permit = permit;
            run_one(setup, batch, idx + 1, topic, brief, signal).await
        });
    }
    let mut outcomes: Vec<ChildOutcome> = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(outcome)) => outcomes.push(outcome),
            Ok(Err(message)) => {
                // 装配级硬失败（目录建不出 / 装配失败）：以子位记 error，不打断整批。
                emit_note("fanout", format!("子探测装配失败: {message}"));
                outcomes.push(ChildOutcome {
                    order: usize::MAX,
                    id: "?".to_string(),
                    topic: "?".to_string(),
                    status: ChildStatus::Error,
                    reply: message,
                    turns: 0,
                    fetched: 0,
                    rejected: 0,
                });
            }
            Err(join) => emit_note("fanout", format!("子探测任务崩溃: {join}")),
        }
    }
    outcomes.sort_by_key(|o| o.order);
    outcomes
}

/// 跑一个子探测：装配 → 父子接线（★）→ 预算介入 → 一轮 → 回收。
async fn run_one(
    setup: Arc<FanoutSetup>,
    batch: u32,
    order: usize,
    topic: String,
    brief: String,
    signal: Option<RunSignal>,
) -> Result<ChildOutcome, String> {
    let agent_id = format!("{}-b{batch:02}-p{order:02}", setup.parent_agent_id);
    let workspace = setup.workspace.join("probes").join(&agent_id);
    std::fs::create_dir_all(&workspace)
        .map_err(|error| format!("创建子工作区 {} 失败: {error}", workspace.display()))?;
    let session_path = setup
        .workspace
        .join("probes")
        .join(format!("{agent_id}.jsonl"));

    let child = AgentSetup {
        session_id: agent_id.clone(),
        session_path: Some(session_path.display().to_string()),
        session: None,
        role: "probe".into(),
        sections: vec![
            crate::prompts::section(crate::prompts::CORE, crate::prompts::ORDER_CORE),
            crate::prompts::section(crate::prompts::PROBE, crate::prompts::ORDER_ROLE),
        ],
        tools: AgentTools::probe(
            setup.fs_root.clone(),
            workspace,
            setup.search.clone(),
            setup.renderer.clone(),
        ),
        model: setup.model.clone(),
        max_tokens: CHILD_MAX_TOKENS,
        write_nudge: None,
        adapter: setup.adapter.clone(),
    };
    let (assembled, tooling) = assemble_agent(child)
        .await
        .map_err(|error| format!("子探测 {agent_id} 装配失败: {error}"))?;

    // ★ scope 父子接线：绑链 + 父经 agent/pre-step 的步数预算介入。
    let face = ParentScope::bind(&assembled.app.root, &agent_id, &setup.parent_agent_id)?;
    let budget = setup.budget.max_steps;
    let exceeded = Arc::new(AtomicBool::new(false));
    let flagged = exceeded.clone();
    face.on_pre_step(move |payload: &PreStepPayload| {
        if payload.step > budget {
            flagged.store(true, Ordering::SeqCst);
            Some(PreStepDecision::Reject)
        } else {
            None
        }
    })
    .map_err(|error| format!("子探测 {agent_id} 介入面注册失败: {error}"))?;

    emit_note(
        "fanout",
        format!("子 [{order}] {topic}：agent {agent_id}（步数预算 {budget}）"),
    );
    // 跑子探测；父取消时**协作收束**：子收 AbortCause::Parent 并短等它收敛。
    let task = child_task_text(&topic, &brief, setup.budget.reply_chars);
    let mut cancelled = false;
    let summary = match signal {
        Some(mut signal) => {
            let turn = run_turn(&assembled.agent, UserMessage::new(task), None);
            tokio::pin!(turn);
            tokio::select! {
                summary = &mut turn => Some(summary),
                _ = signal.cancelled() => {
                    assembled.agent.cancel(AbortCause::Parent, false);
                    let _ = tokio::time::timeout(
                        CHILD_CANCEL_GRACE,
                        assembled.agent.when_idle(),
                    )
                    .await;
                    cancelled = true;
                    emit_note("fanout", format!("子 [{order}] {topic} 收到父级取消（Parent），已收束"));
                    None
                }
            }
        }
        None => Some(run_turn(&assembled.agent, UserMessage::new(task), None).await),
    };
    drop(face); // 介入面寿命 = 子活跃期；到此主动卸载（drop 也会自动回滚）。

    // 回收：子的抓取台账并入父台账（引用先回收，正文留在子会话日志）。
    for record in tooling.evidence.list() {
        setup.evidence.record(record);
    }
    let fetched = tooling.evidence.len();
    let rejected = tooling.evidence.rejections().len();
    let turns = assembled.agent.session().last_turn();

    // 收尾落盘（子会话持久化 + 不变量校验；失败不吞，但不算败）。
    if let Err(error) = assembled.finish().await {
        emit_note("fanout", format!("子 {agent_id} 收尾异常: {error}"));
    }

    let status = if cancelled {
        ChildStatus::Cancelled
    } else if let Some(summary) = &summary {
        if summary.error.is_some() {
            ChildStatus::Error
        } else if exceeded.load(Ordering::SeqCst) {
            ChildStatus::Blocked
        } else {
            ChildStatus::Ok
        }
    } else {
        ChildStatus::Cancelled
    };
    let reply = summary
        .as_ref()
        .map(|summary| summary.reply.trim().to_string())
        .unwrap_or_default();
    emit_note(
        "fanout",
        format!(
            "子 [{order}] {topic} — {}（turn {turns}，台账 {fetched} 条、拒 {rejected} 次）",
            status
        ),
    );
    Ok(ChildOutcome {
        order,
        id: agent_id,
        topic,
        status,
        reply,
        turns,
        fetched,
        rejected,
    })
}

/// 组装回传父模型的文本（蒸馏口径：超限截断 + 指向完整内容的引用）。
pub(super) fn compose(outcomes: &[ChildOutcome], reply_chars: usize) -> String {
    let mut text = format!("fan-out {} 个子探测：\n", outcomes.len());
    for outcome in outcomes {
        let summary = outcome.reply.trim();
        text.push_str(&format!(
            "[{}] {} — {}｜turn {}｜来源台账 {} 条（拒抓 {}）、子会话 <workspace>/probes/{}.jsonl\n",
            outcome.order, outcome.topic, outcome.status, outcome.turns, outcome.fetched,
            outcome.rejected, outcome.id,
        ));
        if outcome.rejected > 0 {
            text.push_str(&format!(
                "    （注：{} 次抓取被拒——反爬页/失败来源不要写进 sources）\n",
                outcome.rejected
            ));
        }
        if summary.is_empty() {
            text.push_str("    （无回复正文：未知原因或预算拒收；细节见子会话日志）\n");
        } else if summary.chars().count() > reply_chars {
            text.push_str(&crate::run::brief(summary, reply_chars));
            text.push_str("\n    （已按蒸馏预算截断；完整内容在子会话日志）\n");
        } else {
            text.push_str(&format!("    {summary}\n"));
        }
    }
    text
}
