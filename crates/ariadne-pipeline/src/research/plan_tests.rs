//! P2 计划即状态的整合测试：**不接真 LLM**（记录型适配器）。
//!
//! 验收三件事：
//! 1. 断点续跑——「取第一个未完成 step」，已完成步**不重做**（也不被改写）；
//! 2. `close_step` 收尾闭环——模型调用后步骤状态落库；
//! 3. 进度保障——模型连续不收束的步骤会被记 `blocked`，循环必然有界。

use std::sync::{Arc, Mutex};

use ariadne_agent::domain::{CloseStepTool, PlanStore, PlanSubmission};
use cos::agent::Agent;
use cos::llm::{ChunkDelta, LlmAdapter, LlmRequest, LlmStream, StreamChunk, ToolCall};
use futures::future::BoxFuture;
use futures::stream;

use super::budget::{Budget, BudgetTracker};
use super::investigate::{run_investigate, Investigate, MAX_STEP_ATTEMPTS};
use super::plan::flush_plan;
use super::stage_agent::{AgentOpener, StageAgent};
use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::db::StateDb;
use crate::run::Stage;

/// 拆会话测试桩：每一步都返回同一个 probe agent（会话不落盘）。
struct ProbeAgents {
    agent: Arc<dyn Agent>,
}

impl AgentOpener for ProbeAgents {
    fn open<'a>(
        &'a self,
        _stage: Stage,
        label: &'a str,
    ) -> BoxFuture<'a, Result<StageAgent, String>> {
        Box::pin(async move {
            Ok(StageAgent::probe(
                self.agent.clone(),
                format!("test-{label}"),
            ))
        })
    }
}

/// 记录型适配器：记录每个请求；`close_current` 模式下对「当前 step 任务轮」回 `close_step` 工具调用。
struct ScriptAdapter {
    requests: Mutex<Vec<String>>,
    close_current: bool,
}

impl ScriptAdapter {
    fn new(close_current: bool) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            close_current,
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl LlmAdapter for ScriptAdapter {
    fn id(&self) -> &str {
        "script"
    }

    fn stream(&self, request: &LlmRequest) -> LlmStream {
        let text = serde_json::to_string(request).unwrap_or_default();
        self.requests.lock().unwrap().push(text.clone());
        // 只在「任务轮」回工具调用：请求的最后一条消息是工具结果时，本轮回文本收尾。
        let last_is_tool_result = last_message_is_tool_result(request);
        let step_id = if self.close_current && !last_is_tool_result {
            current_step_id(&text)
        } else {
            None
        };
        let chunks: Vec<Result<StreamChunk, cos::llm::LlmError>> = match step_id {
            Some(step_id) => {
                let call = ToolCall {
                    call_id: format!("call-{step_id}"),
                    name: "close_step".to_string(),
                    arguments: serde_json::json!({
                        "step_id": step_id,
                        "status": "completed",
                        "result": "关键事实 + https://docs.example/（已抓）"
                    })
                    .to_string(),
                };
                vec![Ok(StreamChunk {
                    delta: ChunkDelta::ToolUse { call },
                    usage: None,
                })]
            }
            None => vec![Ok(StreamChunk::text("（本测试不调用工具）"))],
        };
        Box::pin(stream::iter(chunks))
    }
}

/// 请求的最后一条消息是否为工具结果（工具结果回流后的下一轮该回文本）。
fn last_message_is_tool_result(request: &LlmRequest) -> bool {
    matches!(request.messages.last(), Some(cos::llm::Message::Tool(_)))
}

/// 从请求里解析「当前 step（id=…）」——任务消息层的形状即契约。
fn current_step_id(request_json: &str) -> Option<String> {
    let marker = "当前 step（id=";
    // 取**最后一次**出现：会话历史里还有前面 step 的旧任务消息。
    let start = request_json.rfind(marker)? + marker.len();
    let rest = &request_json[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

/// 装配一个只带 close_step 的最小 agent（测试用）。
async fn assemble_probe(
    adapter: Arc<dyn LlmAdapter>,
    store: Arc<PlanStore>,
) -> Arc<dyn cos::Agent> {
    let setup = AgentSetup {
        session_id: "gen-plan-test".to_string(),
        session_path: None,
        session: None,
        role: "gen".to_string(),
        sections: vec![
            crate::prompts::section(crate::prompts::CORE, crate::prompts::ORDER_CORE),
            crate::prompts::section(crate::prompts::GEN, crate::prompts::ORDER_ROLE),
        ],
        tools: AgentTools::none().with(Arc::new(CloseStepTool::new(store))),
        model: "mock".to_string(),
        max_tokens: 512,
        adapter,
    };
    let (assembled, _) = assemble_agent(setup).await.expect("装配应成功");
    assembled.agent.clone()
}

/// 验收 1：续跑不重做已完成步；未完成步经 close_step 正常收尾。
#[tokio::test(flavor = "multi_thread")]
async fn investigate_skips_completed_steps_and_closes_rest() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("续跑测试").unwrap();
    let insert = db
        .insert_plan_with_steps(
            &domain_id,
            &[
                ("问题一".to_string(), None),
                ("问题二".to_string(), None),
                ("问题三".to_string(), None),
            ],
        )
        .unwrap();
    let steps = db.list_steps(&insert.plan_id).unwrap();
    db.close_step(&steps[0].id, "completed", "旧结果").unwrap();

    let adapter = Arc::new(ScriptAdapter::new(true));
    let plan_store = Arc::new(PlanStore::new());
    let agents = ProbeAgents {
        agent: assemble_probe(adapter.clone(), plan_store.clone()).await,
    };
    let plan = db.active_plan(&domain_id).unwrap().unwrap();
    let outcome = run_investigate(
        Investigate {
            agents: &agents,
            db: &db,
            domain_id: &domain_id,
            cancel: None,
            plan: &plan,
            store: &plan_store,
            budget: &Budget::default(),
            references: &[],
            brief: "",
            framework: "",
        },
        &mut BudgetTracker::new(),
    )
    .await
    .expect("循环应跑完");

    assert_eq!(outcome.completed, 3, "三步全完成");
    assert!(outcome.uncovered.is_empty(), "{:?}", outcome.uncovered);

    let after = db.list_steps(&insert.plan_id).unwrap();
    assert_eq!(
        after[0].execution_res.as_deref(),
        Some("旧结果"),
        "已完成步不该被重做或改写"
    );
    for step in &after[1..] {
        assert_eq!(step.status, "completed", "未完成步应被 close_step 收尾");
    }

    let requests = adapter.requests();
    assert_eq!(
        requests.len(),
        4,
        "两步 × （工具轮 + 收尾轮）= 4 次 LLM 调用"
    );
    assert!(
        !requests
            .iter()
            .any(|r| r.contains(&format!("当前 step（id={}", steps[0].id))),
        "已完成步不该再次成为当前步"
    );
}

/// 验收 3：模型连续不收束 → 步骤记 blocked，循环有界（尝试次数封顶）。
#[tokio::test(flavor = "multi_thread")]
async fn unclosed_step_becomes_blocked_and_loop_is_bounded() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("未收束测试").unwrap();
    let insert = db
        .insert_plan_with_steps(&domain_id, &[("唯一问题".to_string(), None)])
        .unwrap();

    let adapter = Arc::new(ScriptAdapter::new(false));
    let plan_store = Arc::new(PlanStore::new());
    let agents = ProbeAgents {
        agent: assemble_probe(adapter.clone(), plan_store.clone()).await,
    };
    let plan = db.active_plan(&domain_id).unwrap().unwrap();
    let outcome = run_investigate(
        Investigate {
            agents: &agents,
            db: &db,
            domain_id: &domain_id,
            cancel: None,
            plan: &plan,
            store: &plan_store,
            budget: &Budget::default(),
            references: &[],
            brief: "",
            framework: "",
        },
        &mut BudgetTracker::new(),
    )
    .await
    .expect("循环应跑完");

    let steps = db.list_steps(&insert.plan_id).unwrap();
    assert_eq!(steps[0].status, "blocked");
    assert!(
        steps[0]
            .execution_res
            .as_deref()
            .is_some_and(|r| r.contains("未收束")),
        "{:?}",
        steps[0].execution_res
    );
    assert_eq!(outcome.blocked, 1);
    assert_eq!(
        adapter.requests().len(),
        MAX_STEP_ATTEMPTS as usize,
        "尝试次数封顶，循环有界"
    );
}

/// 计划 flush：提交落库 + 拒收留痕进行为信号。
#[test]
fn plan_flush_persists_and_records_rejections() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("计划 flush").unwrap();
    let store = PlanStore::new();
    store.record_rejection("计划条数 2 越界（要求 3–12 条子问题）");
    let submission: PlanSubmission = serde_json::from_value(serde_json::json!({
        "steps": [
            { "question": "甲", "target_grade": "目录级" },
            { "question": "乙" },
            { "question": "丙", "search_hint": "site:example.com" }
        ]
    }))
    .unwrap();
    store.submit(submission);

    let insert = flush_plan(&db, &domain_id, &store, "test#1").expect("应落库");
    assert_eq!(insert.step_count, 3);
    let steps = db.list_steps(&insert.plan_id).unwrap();
    assert_eq!(steps[1].search_hint, None);
    assert_eq!(steps[1].status, "pending");
    assert!(
        steps[0]
            .search_hint
            .as_deref()
            .is_some_and(|h| h.contains("目标等级：目录级")),
        "{:?}",
        steps[0].search_hint
    );

    let signals = db.list_signals(&domain_id).unwrap();
    assert!(
        signals
            .iter()
            .any(|s| s.category.as_deref() == Some("计划门槛")),
        "拒收应留痕为行为信号：{signals:?}"
    );
    assert!(store.take_submission().is_none(), "flush 是 take 语义");
    assert!(store.take_rejections().is_empty(), "拒收应被 drain");
}

/// 预算熔断：步数上限 1 → 只跑一轮，未完成的 step 全部记 blocked（原因写清）。
#[tokio::test(flavor = "multi_thread")]
async fn budget_breaker_blocks_remaining_steps() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("熔断测试").unwrap();
    let insert = db
        .insert_plan_with_steps(
            &domain_id,
            &[
                ("问题一".to_string(), None),
                ("问题二".to_string(), None),
                ("问题三".to_string(), None),
            ],
        )
        .unwrap();

    let adapter = Arc::new(ScriptAdapter::new(false));
    let plan_store = Arc::new(PlanStore::new());
    let agents = ProbeAgents {
        agent: assemble_probe(adapter.clone(), plan_store.clone()).await,
    };
    let plan = db.active_plan(&domain_id).unwrap().unwrap();
    let budget = Budget {
        max_steps: 1,
        max_wall_secs: 0,
        max_tokens: 0,
    };
    let _ = run_investigate(
        Investigate {
            agents: &agents,
            db: &db,
            domain_id: &domain_id,
            cancel: None,
            plan: &plan,
            store: &plan_store,
            budget: &budget,
            references: &[],
            brief: "",
            framework: "",
        },
        &mut BudgetTracker::new(),
    )
    .await
    .expect("循环应跑完");

    let steps = db.list_steps(&insert.plan_id).unwrap();
    assert!(
        steps.iter().all(|s| s.status == "blocked"
            && s.execution_res
                .as_deref()
                .is_some_and(|r| r.contains("预算熔断"))),
        "{steps:?}"
    );
    assert_eq!(adapter.requests().len(), 1, "到顶后不再叫新轮");
}
