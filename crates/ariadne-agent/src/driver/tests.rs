//! 驱动器测试：在途工具打断的两条路（协作收束 / 宽限后硬弃）+ 请求头的段清单留痕。
//!
//! 验收：取消后 turn 及时收束；两条路都给「已记 tool/call、无结果」的调用补
//! 合成 `tool/result`（`tool-call-result-pairing` 不变量不允许悬空）；
//! `request/header` 里能追到本次 system 的段清单（name + order）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cos::agent::Agent;
use cos::core::Context;
use cos::llm::{ChunkDelta, LlmAdapter, LlmRequest, LlmStream, StreamChunk, ToolCall};
use cos::session::SessionEventData;
use cos::system_prompt::PromptSection;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use cos_test_support::{MockAdapter, MockReply};

use crate::profile::{self, AgentProfile};
use crate::RunSignal;

use super::WriteNudge;

/// 协作式工具：等到取消信号后自己收束（子 agent 的 Parent 取消走这条）。
struct CooperativeTool;

impl Tool for CooperativeTool {
    fn name(&self) -> &'static str {
        "cooperative_hang"
    }

    fn description(&self) -> &'static str {
        "测试用：挂起直到取消信号"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }

    fn execute(
        &self,
        ctx: &Context,
        _run: &ToolRun,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ToolOutcome, cos::session::ToolError>>
                + Send
                + 'static,
        >,
    > {
        let signal = ctx.get::<RunSignal>().ok().map(|signal| (*signal).clone());
        Box::pin(async move {
            if let Some(mut signal) = signal {
                signal.cancelled().await;
            }
            Ok(ToolOutcome::ok("已协作中断：子任务已用 Parent 收尾"))
        })
    }
}

/// 不理会取消的工具：等到宽限窗口被硬弃。
struct StubbornTool;

impl Tool for StubbornTool {
    fn name(&self) -> &'static str {
        "stubborn_hang"
    }

    fn description(&self) -> &'static str {
        "测试用：挂起且不理取消"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }

    fn execute(
        &self,
        _ctx: &Context,
        _run: &ToolRun,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ToolOutcome, cos::session::ToolError>>
                + Send
                + 'static,
        >,
    > {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(ToolOutcome::ok("不该走到这里"))
        })
    }
}

/// 装配一个只挂指定工具的测试 agent（脚本：先调一次工具）。
async fn agent_with(tool: Arc<dyn Tool>, tag: &str) -> Arc<dyn Agent> {
    let call = ToolCall {
        call_id: "c1".to_string(),
        name: tool.name().to_string(),
        arguments: "{}".to_string(),
    };
    let adapter = Arc::new(MockAdapter::new(
        tag,
        vec![MockReply::new(vec![StreamChunk {
            delta: ChunkDelta::ToolUse { call },
            usage: None,
        }])],
    ));
    let profile = AgentProfile::new("probe", format!("intr-{tag}")).tool(tool);
    let (_app, agent) = profile::assemble(&profile, adapter, None)
        .await
        .expect("装配应成功");
    agent
}

/// 取消一个跑着的 turn，返回 (摘要, 用时)。
///
/// 走 `run_turn` 的**取消标志**路径（管线里正是这么传的）：标志置位 → 驱动器
/// 收 `AbortCause::User` → 在途工具按本次实现的链路收束。
async fn run_and_cancel(agent: &Arc<dyn Agent>, after: Duration) -> (cos::TurnSummary, Duration) {
    let flag = Arc::new(AtomicBool::new(false));
    let setter = flag.clone();
    tokio::spawn(async move {
        tokio::time::sleep(after).await;
        setter.store(true, Ordering::SeqCst);
    });
    let started = Instant::now();
    let summary = cos::run_turn(agent, cos::UserMessage::new("开始"), Some(&flag)).await;
    (summary, started.elapsed())
}

/// 会话里 tool/call 与 tool/result 的配对计数（不变量：必须相等）。
fn pairing(agent: &Arc<dyn Agent>) -> (usize, usize, Vec<(String, Option<String>)>) {
    let mut calls = 0usize;
    let mut results = 0usize;
    let mut result_details = Vec::new();
    for event in agent.session().events() {
        match &event.data {
            SessionEventData::ToolCall { .. } => calls += 1,
            SessionEventData::ToolResult { message, error, .. } => {
                results += 1;
                result_details.push((
                    message.content.clone(),
                    error.as_ref().map(|e| e.code.clone()),
                ));
            }
            _ => {}
        }
    }
    (calls, results, result_details)
}

/// 协作式：取消后工具自行收束，turn 立即收尾（远快于宽限窗口）。
#[tokio::test(flavor = "multi_thread")]
async fn cooperative_tool_finishes_promptly_on_cancel() {
    let agent = agent_with(Arc::new(CooperativeTool), "coop").await;
    let (summary, elapsed) = run_and_cancel(&agent, Duration::from_millis(120)).await;

    assert!(summary.cancelled, "turn 应以取消收束");
    assert!(
        elapsed < Duration::from_millis(1500),
        "协作路径应远快于宽限窗口（实测 {elapsed:?}）"
    );
    let (calls, results, details) = pairing(&agent);
    assert_eq!(calls, results, "tool/call 与 tool/result 必须配对");
    assert!(
        details[0].0.contains("已协作中断"),
        "模型可见协作中断的真实结果: {details:?}"
    );
}

/// 硬弃：工具不理取消，宽限窗口后被丢弃并补合成结果。
#[tokio::test(flavor = "multi_thread")]
async fn stubborn_tool_is_hard_dropped_after_grace() {
    let agent = agent_with(Arc::new(StubbornTool), "stubborn").await;
    let (summary, elapsed) = run_and_cancel(&agent, Duration::from_millis(120)).await;

    assert!(summary.cancelled, "turn 应以取消收束");
    assert!(
        elapsed >= Duration::from_millis(1900) && elapsed < Duration::from_secs(6),
        "应走宽限窗口（实测 {elapsed:?}）"
    );
    let (calls, results, details) = pairing(&agent);
    assert_eq!(calls, results, "硬弃也要补合成结果（配对不变量）");
    assert_eq!(details[0].1.as_deref(), Some("INTERRUPTED"), "{details:?}");
    assert!(
        details[0].0.contains("宽限内未收束"),
        "合成结果要写清为什么: {details:?}"
    );
}

/// 装配一个带两段提示词的测试 agent（脚本：直接回一句话，不调工具）。
async fn agent_with_sections(tag: &str) -> Arc<dyn Agent> {
    let adapter = Arc::new(MockAdapter::new(
        tag,
        vec![MockReply::new(vec![StreamChunk {
            delta: ChunkDelta::Text {
                text: "好".to_string(),
            },
            usage: None,
        }])],
    ));
    let profile = AgentProfile::new("probe", format!("trace-{tag}"))
        .section(PromptSection::new("core", 10, "跨线纪律"))
        .section(PromptSection::new("probe", 20, "探测角色"));
    let (_app, agent) = profile::assemble(&profile, adapter, None)
        .await
        .expect("装配应成功");
    agent
}

/// 段清单进 `request/header`：每次请求都能查到「这次 system 由哪些段按什么序拼成」。
#[tokio::test(flavor = "multi_thread")]
async fn request_header_records_the_section_trace() {
    let agent = agent_with_sections("trace").await;
    cos::run_turn(&agent, cos::UserMessage::new("开始"), None).await;

    let trace: Vec<(String, i64)> = agent
        .session()
        .events()
        .iter()
        .find_map(|event| match &event.data {
            SessionEventData::RequestHeader { header } => {
                let sections = header.config.get("sections")?.as_array()?.clone();
                Some(
                    sections
                        .iter()
                        .map(|section| {
                            (
                                section["name"].as_str().unwrap_or("?").to_string(),
                                section["order"].as_i64().unwrap_or_default(),
                            )
                        })
                        .collect(),
                )
            }
            _ => None,
        })
        .expect("会话里应有 request/header");

    assert_eq!(
        trace,
        vec![("core".to_string(), 10), ("probe".to_string(), 20)],
        "header 里要能追到段清单与段序（按 order 升序）"
    );
}

/// 立即返回的工具（落笔提醒测试用：工具步要能跑完）。
struct NoopTool;

impl Tool for NoopTool {
    fn name(&self) -> &'static str {
        "noop"
    }

    fn description(&self) -> &'static str {
        "测试用：立即返回"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }

    fn execute(
        &self,
        _ctx: &Context,
        _run: &ToolRun,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ToolOutcome, cos::session::ToolError>>
                + Send
                + 'static,
        >,
    > {
        Box::pin(async move { Ok(ToolOutcome::ok("ok")) })
    }
}

/// 按脚本建 agent；`nudge` 装配到 root（驱动器从服务里读）。
async fn agent_with_script(
    tag: &str,
    script: Vec<MockReply>,
    nudge: Option<WriteNudge>,
) -> Arc<dyn Agent> {
    let adapter = Arc::new(MockAdapter::new(tag, script));
    let profile = AgentProfile::new("probe", format!("script-{tag}")).tool(Arc::new(NoopTool));
    let config = cos::RunConfig {
        config_path: None,
        session_id: profile.session_id.clone(),
        agent_driver: Some(crate::anchor().to_string()),
        ..Default::default()
    };
    let app = cos::assemble(&config).await.expect("装配应成功");
    if let Some(nudge) = nudge {
        app.root.provide(nudge).expect("注册落笔提醒");
    }
    profile::create(&app.root, &profile, adapter, None)
        .await
        .expect("创建应成功")
}

fn tool_reply() -> MockReply {
    MockReply::new(vec![StreamChunk {
        delta: ChunkDelta::ToolUse {
            call: ToolCall {
                call_id: "c1".to_string(),
                name: "noop".to_string(),
                arguments: "{}".to_string(),
            },
        },
        usage: None,
    }])
}

/// 连续只调工具、不写正文时，驱动器把提醒塞进下一步；模型随后写正文，轮正常收束。
#[tokio::test(flavor = "multi_thread")]
async fn write_nudge_fires_after_tool_only_steps() {
    let script = vec![tool_reply(), tool_reply(), MockReply::text("正文")];
    let nudge = WriteNudge {
        after_tool_steps: 2,
        first: "该写正文了",
        second: "仍然没有正文",
    };
    let agent = agent_with_script("nudge", script, Some(nudge)).await;
    let summary = cos::run_turn(&agent, cos::UserMessage::new("开始"), None).await;

    assert!(summary.error.is_none(), "{:?}", summary.error);
    assert_eq!(summary.reply, "正文");

    let nudges: Vec<String> = agent
        .session()
        .events()
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::UserMessage(message) if message.content == "该写正文了" => {
                Some(message.content.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(nudges.len(), 1, "提醒只应投递一次: {nudges:?}");
}

/// 空响应（网关只回 usage / 模型没写）必须是错误，不能伪装成 Completed。
#[tokio::test(flavor = "multi_thread")]
async fn empty_reply_is_an_error_not_a_completed_turn() {
    let adapter = Arc::new(MockAdapter::new(
        "empty",
        vec![MockReply::new(vec![StreamChunk::text("")])],
    ));
    let profile = AgentProfile::new("probe", "empty-probe");
    let (_app, agent) = profile::assemble(&profile, adapter, None)
        .await
        .expect("装配应成功");
    let summary = cos::run_turn(&agent, cos::UserMessage::new("开始"), None).await;

    let error = summary.error.unwrap_or_default();
    assert!(error.contains("空响应"), "应报空响应错误: {error}");
    assert!(summary.reply.is_empty());
}

/// 同轮续跑：装配方置位后，驱动器不新开 turn，从失败轮的最后一个 step 之后接着跑。
#[tokio::test(flavor = "multi_thread")]
async fn resume_turn_continues_the_same_turn() {
    // 失败轮的日志：turn/start → 一步 → （尾部 turn/end 已由 prepare_resume 摘掉）
    let session = cos::session::Session::new("resume");
    session.append(SessionEventData::TurnStart { turn: 1 });
    session.append(SessionEventData::UserMessage(cos::UserMessage::new("开始")));
    session.append(SessionEventData::StepStart { turn: 1, step: 1 });
    session.append(SessionEventData::StepEnd { turn: 1, step: 1 });

    let adapter = Arc::new(MockAdapter::new(
        "resume",
        vec![MockReply::text("补上正文")],
    ));
    let profile = AgentProfile::new("probe", "resume-probe");
    let config = cos::RunConfig {
        config_path: None,
        session_id: profile.session_id.clone(),
        agent_driver: Some(crate::anchor().to_string()),
        ..Default::default()
    };
    let app = cos::assemble(&config).await.expect("装配应成功");
    let agent = profile::create(&app.root, &profile, adapter, Some(session))
        .await
        .expect("创建应成功");
    app.root
        .get::<super::ResumeTurn>()
        .expect("续跑服务应已注册")
        .request(1);

    agent.followup(cos::UserMessage::new("继续本节"));
    agent.when_idle().await;

    let events = agent.session().events();
    let starts: Vec<u32> = events
        .iter()
        .filter_map(|event| match event.data {
            SessionEventData::TurnStart { turn } => Some(turn),
            _ => None,
        })
        .collect();
    assert_eq!(starts, vec![1], "续跑不能再写 turn/start");
    let steps: Vec<u32> = events
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::StepStart { turn: 1, step } => Some(*step),
            _ => None,
        })
        .collect();
    assert_eq!(steps, vec![1, 2], "从失败轮最后一个 step 之后接着编号");
    let end = events.iter().rev().find_map(|event| match &event.data {
        SessionEventData::TurnEnd { turn: 1, reason } => Some(reason.clone()),
        _ => None,
    });
    assert!(
        matches!(end, Some(cos::session::TurnEndReason::Completed)),
        "续跑成功后应补上 completed 收口: {end:?}"
    );
    let reply: String = events
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::AssistantMessage {
                turn: 1, message, ..
            } => Some(message.text()),
            _ => None,
        })
        .collect();
    assert!(reply.contains("补上正文"), "{reply}");
}

/// 永不吐分片的适配器：模拟「SSE 连接还开着，但一个 chunk 都不来」。
struct HangingAdapter;

impl LlmAdapter for HangingAdapter {
    fn id(&self) -> &str {
        "hanging"
    }

    fn stream(&self, _request: &LlmRequest) -> LlmStream {
        Box::pin(futures::stream::pending())
    }
}

/// 模型流静默超过空闲上限：turn 以超时错误收束，而不是永远挂着。
#[tokio::test(start_paused = true)]
async fn silent_model_stream_times_out() {
    let adapter = Arc::new(HangingAdapter);
    let profile = AgentProfile::new("probe", "idle-timeout");
    let (_app, agent) = profile::assemble(&profile, adapter, None)
        .await
        .expect("装配应成功");

    let summary = cos::run_turn(&agent, cos::UserMessage::new("hi"), None).await;
    let error = summary.error.expect("应因模型静默超时而失败");
    assert!(error.contains("没有返回"), "{error}");
}
