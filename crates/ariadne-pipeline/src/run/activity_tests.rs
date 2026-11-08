//! `run/activity` 的整合测试：**真实装配 + 真实驱动器**（MockAdapter 脚本化），
//! 验证工具往返真的会到 activity 出口。
//!
//! 为什么值得单独跑这一遍：`activity.rs` 的单元测试是手动派发事件的，证明的是监听器
//! 本身；这一条证明的是**接线**——工具注册表的分发（`ScopeTarget::All`）与驱动器的
//! 定向 emit（`Key("agent:<id>")`）都真的能到装配根上那个无 tag 监听器手里。

use std::sync::{Arc, Mutex};

use cos::core::Context;
use cos::llm::{ChunkDelta, FinishReason, LlmAdapter, StreamChunk, ToolCall};
use cos::tools::{Tool, ToolOutcome, ToolRun};
use cos::{run_turn, UserMessage};
use cos_test_support::{MockAdapter, MockReply};

use super::{attach_tool_activity, Activity, ActivitySink};
use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::prompts;

/// 回声工具：把参数原样回给模型（无 IO，只需要进注册表、被真实执行一次）。
struct EchoTool;

impl Tool for EchoTool {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn description(&self) -> &'static str {
        "测试用：回显参数"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ToolOutcome, cos::session::ToolError>>
                + Send
                + 'static,
        >,
    > {
        let echoed = run.arguments.to_string();
        Box::pin(async move { Ok(ToolOutcome::ok(echoed)) })
    }
}

/// 一轮的脚本：先调一次工具，再给正文收尾。
fn tool_then_text() -> Vec<MockReply> {
    vec![
        MockReply::new(vec![
            StreamChunk {
                delta: ChunkDelta::ToolUse {
                    call: ToolCall {
                        call_id: "c1".to_string(),
                        name: "echo".to_string(),
                        arguments: "{\"x\":1}".to_string(),
                    },
                },
                usage: None,
            },
            StreamChunk {
                delta: ChunkDelta::Finish {
                    reason: FinishReason::ToolCalls,
                },
                usage: None,
            },
        ]),
        MockReply::text("收尾"),
    ]
}

/// 真实装配跑一轮：工具开始 / 结束都到 activity 出口，顺序与内容都对。
#[tokio::test]
async fn activity_face_sees_real_tool_round_trip() {
    let adapter: Arc<dyn LlmAdapter> = Arc::new(MockAdapter::new("mock", tool_then_text()));
    let setup = AgentSetup {
        session_id: "activity-test".to_string(),
        session_path: None,
        session: None,
        role: "test".to_string(),
        sections: vec![prompts::section(prompts::CORE, prompts::ORDER_CORE)],
        tools: AgentTools::none().with(Arc::new(EchoTool)),
        model: "mock".to_string(),
        max_tokens: 1024,
        write_nudge: None,
        adapter,
    };
    let (assembled, _tooling) = assemble_agent(setup).await.expect("装配应成功");

    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_seen = seen.clone();
    let sink: ActivitySink = Arc::new(move |activity: &Activity| {
        sink_seen.lock().unwrap().push(activity.to_line());
    });
    let _face = attach_tool_activity(&assembled.app.root, sink).expect("接线应成功");

    let summary = run_turn(&assembled.agent, UserMessage::new("随便问点什么"), None).await;
    assert!(
        summary.error.is_none(),
        "一轮应正常收束：{:?}",
        summary.error
    );

    let seen = seen.lock().unwrap();
    let started = seen
        .iter()
        .position(|line| line.contains("\"kind\":\"tool_start\""));
    let done = seen
        .iter()
        .position(|line| line.contains("\"kind\":\"tool_done\""));
    assert!(started.is_some(), "应收到工具开始：{seen:?}");
    assert!(
        done.is_some() && done > started,
        "结束应排在开始之后：{seen:?}"
    );
    let start_line = &seen[started.unwrap()];
    assert!(
        start_line.contains("\"name\":\"echo\""),
        "开始那行应带工具名：{start_line}"
    );
    assert!(
        seen[done.unwrap()].contains("\"ok\":true"),
        "回声工具应报成功：{:?}",
        seen[done.unwrap()]
    );
}
