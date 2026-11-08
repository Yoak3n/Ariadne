//! `research/fanout` 的整合测试：**不用真 LLM**（`cos-test-support` 的 MockAdapter），
//! 驱真实 ariadne-loop 驱动器 + 真实装配，验证三件事：
//!
//! 1. scope 父子接线真实可达——父介入面经 `agent/pre-step` 上游 waterfall 拒收
//!    超预算 step（handoff §5.8 ★ 的验收事实）；
//! 2. 子探测全流程（装配 → 一轮 → 回收 → 子会话落盘 / 台账并入口）；
//! 3. `spawn_research` 工具的参数纪律（条数上限 / 形状错误整体报错）。

use std::path::Path;
use std::sync::Arc;

use ariadne_agent::domain::EvidenceStore;
use ariadne_agent::RunSignal;
use cos::core::Context;
use cos::llm::{LlmStream, StreamChunk};
use cos::tools::{Tool, ToolCaller, ToolRegistry, ToolRun};
use cos_test_support::{MockAdapter, MockReply};

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::research::fanout::{parse_tasks, ChildBudget, FanoutSetup, SpawnResearchTool};

/// 一次性临时工作区。
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ariadne-fanout-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("临时目录应可创建");
    dir
}

fn clean_up(workspace: &Path) {
    if let Err(error) = std::fs::remove_dir_all(workspace) {
        eprintln!("清理临时目录失败: {error}");
    }
}

/// 以 MockAdapter 组一份接线。
fn setup_with(workspace: &Path, adapter: Arc<MockAdapter>, budget: ChildBudget) -> FanoutSetup {
    FanoutSetup {
        parent_agent_id: "gen-test".to_string(),
        workspace: workspace.to_path_buf(),
        fs_root: workspace.to_path_buf(),
        search: None,
        renderer: None,
        evidence: Arc::new(EvidenceStore::new()),
        adapter,
        model: "mock".to_string(),
        budget,
    }
}

/// 一次 `spawn_research` 调用（直接打工具处理面，不经父驱动器）。
async fn call(
    tool: &SpawnResearchTool,
    tasks: serde_json::Value,
) -> Result<cos::tools::ToolOutcome, cos::session::ToolError> {
    call_with_ctx(tool, &Context::root(), tasks).await
}

/// 同上，但用指定 ctx（取消渠道等要注入时用）。
async fn call_with_ctx(
    tool: &SpawnResearchTool,
    ctx: &Context,
    tasks: serde_json::Value,
) -> Result<cos::tools::ToolOutcome, cos::session::ToolError> {
    let run = ToolRun {
        call_id: "c1".to_string(),
        name: "spawn_research".to_string(),
        arguments: tasks,
        turn: 1,
        step: 1,
        caller: ToolCaller {
            role: "gen".to_string(),
        },
    };
    Tool::execute(tool, ctx, &run).await
}

/// 慢适配器：流一直挂着（模拟长 LLM 往返）——只有取消能打断它。
struct SlowAdapter;

impl cos::llm::LlmAdapter for SlowAdapter {
    fn id(&self) -> &str {
        "slow"
    }

    fn stream(&self, _request: &cos::llm::LlmRequest) -> LlmStream {
        Box::pin(futures::stream::once(async {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            Ok(StreamChunk::text("太晚了"))
        }))
    }
}

/// `probe` 工具面不挂 `write_card`（子 agent 口径：只答问题、只取材）。
#[tokio::test(flavor = "multi_thread")]
async fn probe_toolface_has_no_write_card() {
    let workspace = scratch("probe-face");
    let setup = AgentSetup {
        session_id: "probe-face-test".to_string(),
        session_path: None,
        session: None,
        role: "probe".to_string(),
        sections: vec![
            crate::prompts::section(crate::prompts::CORE, crate::prompts::ORDER_CORE),
            crate::prompts::section(crate::prompts::PROBE, crate::prompts::ORDER_ROLE),
        ],
        tools: AgentTools::probe(&workspace, &workspace, None, None),
        model: "m".to_string(),
        max_tokens: 1024,
        write_nudge: None,
        adapter: Arc::new(MockAdapter::new("m", vec![MockReply::text("x")])),
    };
    let (assembled, _) = assemble_agent(setup).await.expect("装配应成功");
    let registry = assembled
        .app
        .root
        .get::<ToolRegistry>()
        .expect("工具注册表应在");
    let names: Vec<String> = registry
        .list()
        .iter()
        .map(|t| t.name().to_string())
        .collect();
    drop(assembled);
    assert!(
        !names.iter().any(|name| name == "write_card"),
        "probe 工具面不得含 write_card: {names:?}"
    );
    assert!(
        names.iter().any(|name| name == "fetch_source"),
        "probe 工具面应有 fetch_source: {names:?}"
    );
    clean_up(&workspace);
}

/// 单子任务全流程：回复回流 + 子会话落盘。
#[tokio::test(flavor = "multi_thread")]
async fn one_probe_returns_distilled_reply() {
    let workspace = scratch("one-probe");
    let adapter = Arc::new(MockAdapter::new(
        "one-probe",
        vec![MockReply::text("结论：官方文档确认此事（会真抓来源）")],
    ));
    let tool = SpawnResearchTool::new(setup_with(
        &workspace,
        adapter.clone(),
        ChildBudget::default(),
    ));
    let tasks = serde_json::json!({
        "tasks": [{ "topic": "示例主题", "brief": "核实官方文档的要点" }]
    });
    let outcome = call(&tool, tasks).await.expect("工具应成功");

    assert!(!outcome.is_error, "正常路径不应报错: {}", outcome.content);
    assert!(
        outcome.content.contains("[1] 示例主题 — ok"),
        "{}",
        outcome.content
    );
    assert!(
        outcome.content.contains("官方文档确认"),
        "子回复应回流: {}",
        outcome.content
    );
    // 子会话文件落在 workspace/probes/ 下
    let session_file = std::fs::read_dir(workspace.join("probes"))
        .expect("probes 目录应在")
        .filter_map(|entry| entry.ok())
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .expect("应有子会话日志");
    assert!(session_file.metadata().unwrap().len() > 0, "会话日志非空");
    assert!(adapter.exhausted(), "LLM 恰好被调用一次");
    clean_up(&workspace);
}

/// ★ 预算介入走的是 scope 父子链：步数上限 0 → 首个 step 即被父监听器拒收，
/// LLM 一次都不会被调用（作用在驱动器分发面上，真实生效）。
#[tokio::test(flavor = "multi_thread")]
async fn zero_budget_blocks_probe_via_parent_scope() {
    let workspace = scratch("blocked-probe");
    let adapter = Arc::new(MockAdapter::new(
        "blocked",
        vec![MockReply::text("这句话不应被产生")],
    ));
    let setup = setup_with(
        &workspace,
        adapter.clone(),
        ChildBudget {
            max_steps: 0,
            reply_chars: 1600,
        },
    );
    let tool = SpawnResearchTool::new(setup);
    let tasks = serde_json::json!({
        "tasks": [{ "topic": "预算题", "brief": "应被预算拦截" }]
    });
    let outcome = call(&tool, tasks).await.expect("工具应成功");

    assert!(
        outcome.content.contains("blocked（步数预算"),
        "子应被预算拒收: {}",
        outcome.content
    );
    assert!(
        !outcome.content.contains("不应被产生"),
        "LLM 的回复不应出现: {}",
        outcome.content
    );
    assert!(
        !adapter.exhausted(),
        "LLM 应一次都没被调用（预算在 step 层挡下）"
    );
    clean_up(&workspace);
}

/// 两个子任务并发跑完，回复都进结果（顺序不敏感）。
#[tokio::test(flavor = "multi_thread")]
async fn two_probes_concurrently_report() {
    let workspace = scratch("two-probes");
    let adapter = Arc::new(MockAdapter::new(
        "two",
        vec![MockReply::text("探针甲完成"), MockReply::text("探针乙完成")],
    ));
    let tool = SpawnResearchTool::new(setup_with(
        &workspace,
        adapter.clone(),
        ChildBudget::default(),
    ));
    let tasks = serde_json::json!({
        "tasks": [
            { "topic": "主题甲", "brief": "调查甲" },
            { "topic": "主题乙", "brief": "调查乙" }
        ]
    });
    let outcome = call(&tool, tasks).await.expect("工具应成功");

    assert!(outcome.content.contains("主题甲"), "{}", outcome.content);
    assert!(outcome.content.contains("主题乙"), "{}", outcome.content);
    assert!(
        outcome.content.contains("探针甲完成"),
        "{}",
        outcome.content
    );
    assert!(
        outcome.content.contains("探针乙完成"),
        "{}",
        outcome.content
    );
    clean_up(&workspace);
}

/// 超出并发上限 / 空列表 / 形状错 / 条目缺字段：整体报错（模型自行纠正）。
#[test]
fn task_arity_and_shape_are_enforced() {
    let empty = parse_tasks(&serde_json::json!({ "tasks": [] })).expect_err("空列表应报错");
    assert!(empty.contains("至少 1 条"), "{empty}");

    let overflow = parse_tasks(&serde_json::json!({
        "tasks": (0..5)
            .map(|i| serde_json::json!({"topic": format!("{i}"), "brief": "x"}))
            .collect::<Vec<_>>()
    }))
    .expect_err("超过并发上限应报错");
    assert!(overflow.contains("最多"), "{overflow}");

    let shape =
        parse_tasks(&serde_json::json!({ "tasks": "not-an-array" })).expect_err("形状错误应报错");
    assert!(shape.contains("tasks"), "{shape}");

    let missing = parse_tasks(&serde_json::json!({ "tasks": [{ "topic": "甲" }] }))
        .expect_err("缺 brief 应报错");
    assert!(missing.contains("brief"), "{missing}");
}

/// 超预算的回复要被截断并注明（蒸馏口径）。
#[tokio::test(flavor = "multi_thread")]
async fn long_reply_is_truncated_to_budget() {
    let workspace = scratch("truncation");
    let long = "字".repeat(80);
    let adapter = Arc::new(MockAdapter::new("trunc", vec![MockReply::text(&long)]));
    let tool = SpawnResearchTool::new(setup_with(
        &workspace,
        adapter.clone(),
        ChildBudget {
            max_steps: 12,
            reply_chars: 10,
        },
    ));
    let tasks = serde_json::json!({ "tasks": [{ "topic": "长文得截", "brief": "brief" }] });
    let outcome = call(&tool, tasks).await.expect("工具应成功");

    assert!(
        outcome.content.contains("已按蒸馏预算截断"),
        "{}",
        outcome.content
    );
    assert!(
        !outcome
            .content
            .contains("字字字字字字字字字字字字字字字字字字字字字字字字字字"),
        "长文不应整段回流: {}",
        outcome.content
    );
    clean_up(&workspace);
}

/// ★ 父取消：在途子探测被 `AbortCause::Parent` 打断，工具及时返回（不等 30s 慢流）。
#[tokio::test(flavor = "multi_thread")]
async fn parent_cancel_stops_children_and_returns_promptly() {
    let workspace = scratch("cancel");
    let (tx, rx) = tokio::sync::watch::channel(false);
    let ctx = Context::root();
    ctx.provide(RunSignal::from_receiver(rx))
        .expect("注入取消渠道");

    let setup = FanoutSetup {
        parent_agent_id: "gen-cancel".to_string(),
        workspace: workspace.clone(),
        fs_root: workspace.clone(),
        search: None,
        renderer: None,
        evidence: Arc::new(EvidenceStore::new()),
        adapter: Arc::new(SlowAdapter),
        model: "mock".to_string(),
        budget: ChildBudget::default(),
    };
    let tool = SpawnResearchTool::new(setup);
    let tasks = serde_json::json!({
        "tasks": [
            { "topic": "慢题甲", "brief": "会被取消" },
            { "topic": "慢题乙", "brief": "会被取消" }
        ]
    });

    let canceller = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let _ = tx.send(true);
    });
    let started = std::time::Instant::now();
    let outcome = call_with_ctx(&tool, &ctx, tasks)
        .await
        .expect("工具应正常返回");
    let elapsed = started.elapsed();
    canceller.await.unwrap();

    assert!(
        outcome.content.contains("cancelled（父级取消）"),
        "取消的子应如实标记: {}",
        outcome.content
    );
    assert!(
        elapsed < std::time::Duration::from_secs(4),
        "取消后应及时返回（实测 {elapsed:?}；慢流本身要 30s）"
    );
    clean_up(&workspace);
}
