//! 构建阶段「打回重做」的整合测试：**不接真 LLM**（脚本适配器）。
//!
//! 验收三件事：
//! 1. 第一版被工具层拒收后，违规清单会作为下一轮任务消息回给模型，第二版通过并落库；
//! 2. 连续失败有界——到 [`MAX_BUILD_ATTEMPTS`] 就收束，不会无限重试；
//! 3. 证据门槛 / 教材锚点在 `handle_build` 这一层独立可测（直接喂仓储）。
//!
//! 图谱走 `submit_graph` / `finish_graph` 工具（不再从正文抠 ```json 块）。

use std::sync::{Arc, Mutex};

use ariadne_agent::domain::{
    EvidenceStore, FinishGraphTool, GraphStore, GraphSubmission, SubmitGraphTool,
    MAX_NODES_PER_CALL,
};
use cos::llm::{ChunkDelta, LlmAdapter, LlmRequest, LlmStream, StreamChunk, ToolCall};
use futures::stream;

use super::build::{handle_build, BuildOutcome};
use super::build_retry::{run_build_stage, MAX_BUILD_ATTEMPTS};
use super::turn::{StageContext, StageSink};
use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::db::{StateDb, UserSource};
use crate::run::Stage;

/// 脚本适配器：按调用序返回预设的 chunk 脚本；记录每次请求的 JSON 供断言。
struct ScriptAdapter {
    replies: Vec<Vec<StreamChunk>>,
    requests: Mutex<Vec<String>>,
}

impl ScriptAdapter {
    fn new(replies: Vec<Vec<StreamChunk>>) -> Self {
        Self {
            replies,
            requests: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl LlmAdapter for ScriptAdapter {
    fn id(&self) -> &str {
        "build-script"
    }

    fn stream(&self, request: &LlmRequest) -> LlmStream {
        let record = serde_json::to_string(request).unwrap_or_default();
        let index = {
            let mut requests = self.requests.lock().unwrap();
            requests.push(record);
            requests.len() - 1
        };
        // 用尽脚本后重复最后一条（用于「一直不合格」的用例）。
        let chunks = self
            .replies
            .get(index)
            .or_else(|| self.replies.last())
            .cloned()
            .unwrap_or_default();
        Box::pin(stream::iter(chunks.into_iter().map(Ok)))
    }
}

/// 8 个根节点（本次真实失败的形状）：单根要求不过。
fn invalid_graph() -> serde_json::Value {
    let mut nodes = Vec::new();
    for i in 0..8 {
        nodes.push(serde_json::json!({
            "id": format!("R{i}"),
            "label": format!("根{i}"),
            "depth": 1,
            "evidence": "属推断待验"
        }));
    }
    serde_json::json!({
        "nodes": nodes,
        "edges": [],
        "terms": [],
        "path": [],
        "sources": [],
        "path_entries": []
    })
}

/// 合规最小图：1 个根 + 5 个一级分支 + 每支 3 叶 = 21 节点。
fn valid_graph() -> serde_json::Value {
    valid_graph_with_source(None)
}

/// 同形图谱；给了 `hash` 时第一个分支锚定到用户资料 S1。
fn valid_graph_with_source(hash: Option<&str>) -> serde_json::Value {
    let mut nodes = vec![serde_json::json!({
        "id": "R",
        "label": "测试域",
        "depth": 1,
        "evidence": "属推断待验"
    })];
    for b in 0..5 {
        let mut branch = serde_json::json!({
            "id": format!("B{b}"),
            "label": format!("分支{b}"),
            "parent": "R",
            "depth": 2,
            "tier": "学习",
            "evidence": "属推断待验"
        });
        if b == 0 && hash.is_some() {
            branch["evidence"] = serde_json::json!("锚定依据");
            branch["sources"] = serde_json::json!(["S1"]);
        }
        nodes.push(branch);
        for i in 0..3 {
            nodes.push(serde_json::json!({
                "id": format!("L{b}-{i}"),
                "label": format!("叶{b}-{i}"),
                "parent": format!("B{b}"),
                "depth": 3,
                "tier": "学习",
                "evidence": "属推断待验"
            }));
        }
    }
    let sources = match hash {
        Some(hash) => serde_json::json!([{
            "id": "S1",
            "title": "用户讲义",
            "grade": "锚定",
            "fingerprint": hash
        }]),
        None => serde_json::json!([]),
    };
    serde_json::json!({
        "nodes": nodes,
        "edges": [],
        "terms": [],
        "path": [],
        "sources": sources,
        "path_entries": []
    })
}

/// 把整图拆成工具允许的批次（节点每批 ≤[`MAX_NODES_PER_CALL`]；其余字段放第一批）。
fn split_batches(graph: serde_json::Value) -> Vec<GraphSubmission> {
    let full: GraphSubmission = serde_json::from_value(graph).expect("图谱形状应可解析");
    let mut batches: Vec<GraphSubmission> = full
        .nodes
        .chunks(MAX_NODES_PER_CALL)
        .map(|chunk| GraphSubmission {
            nodes: chunk.to_vec(),
            ..GraphSubmission::default()
        })
        .collect();
    if batches.is_empty() {
        batches.push(GraphSubmission::default());
    }
    let first = &mut batches[0];
    first.edges = full.edges;
    first.terms = full.terms;
    first.sources = full.sources;
    first.path = full.path;
    first.path_entries = full.path_entries;
    batches
}

/// 把一张图的 JSON 变成「已提交并收尾」的仓储（直接测 `handle_build` 用）。
fn store_with(graph: serde_json::Value) -> GraphStore {
    let store = GraphStore::new();
    for batch in split_batches(graph) {
        store.submit(batch).expect("批提交应通过");
    }
    store.finish().expect("finish 应通过");
    store
}

/// 脚本：按批提交（每批一个 submit_graph 工具调用）+ 一次 finish_graph。
fn submit_script(graph: &serde_json::Value) -> Vec<StreamChunk> {
    let mut chunks: Vec<StreamChunk> = split_batches(graph.clone())
        .into_iter()
        .enumerate()
        .map(|(index, batch)| StreamChunk {
            delta: ChunkDelta::ToolUse {
                call: ToolCall {
                    call_id: format!("call-submit-{index}"),
                    name: "submit_graph".to_string(),
                    arguments: serde_json::to_string(&batch).expect("批次应可序列化"),
                },
            },
            usage: None,
        })
        .collect();
    chunks.push(StreamChunk {
        delta: ChunkDelta::ToolUse {
            call: ToolCall {
                call_id: "call-finish".to_string(),
                name: "finish_graph".to_string(),
                arguments: "{}".to_string(),
            },
        },
        usage: None,
    });
    chunks
}

/// 工具轮之后的收尾回复：无工具调用 → turn 结束。
fn done_script() -> Vec<StreamChunk> {
    vec![StreamChunk::text("已提交")]
}

async fn assemble_probe(
    adapter: Arc<dyn LlmAdapter>,
    store: Arc<GraphStore>,
) -> Arc<dyn cos::Agent> {
    let tools = AgentTools::none()
        .with(Arc::new(SubmitGraphTool::new(store.clone())))
        .with(Arc::new(FinishGraphTool::new(store)));
    let setup = AgentSetup {
        session_id: "gen-build-test".to_string(),
        session_path: None,
        session: None,
        role: "gen".to_string(),
        sections: crate::prompts::stage_order(Stage::Build),
        tools,
        model: "mock".to_string(),
        max_tokens: 1024,
        adapter,
    };
    let (assembled, _) = assemble_agent(setup).await.expect("装配应成功");
    assembled.agent.clone()
}

fn test_sink<'a>(
    db: &'a StateDb,
    domain_id: &'a str,
    session: &'a cos::session::Session,
) -> StageSink<'a> {
    StageSink {
        db,
        domain_id,
        session_id: "test-build",
        session,
        cancel: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rejected_build_is_sent_back_and_retried() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("打回测试").unwrap();
    let store = Arc::new(GraphStore::new());
    let adapter = Arc::new(ScriptAdapter::new(vec![
        submit_script(&invalid_graph()),
        done_script(),
        submit_script(&valid_graph()),
        done_script(),
    ]));
    let agent = assemble_probe(adapter.clone(), store.clone()).await;
    let evidence = EvidenceStore::new();
    let session = cos::session::Session::new("test-build");
    let sink = test_sink(&db, &domain_id, &session);

    let ctx = StageContext {
        domain: "打回测试",
        workspace: ".",
        references: &[],
        brief: "",
        framework: "",
    };
    let inserted = run_build_stage(&agent, &sink, Stage::Build, &ctx, &evidence, "", &store).await;
    assert!(inserted.is_some(), "第二版应通过并落库");

    let requests = adapter.requests();
    assert_eq!(requests.len(), 4, "每版两次请求（工具轮 + 收尾轮）");
    assert!(
        requests[2].contains("违规清单"),
        "打回轮的请求应带违规清单：{}",
        &requests[2][..requests[2].len().min(400)]
    );
    assert!(
        requests[2].contains("根节点数"),
        "打回清单应点名根节点数违规"
    );

    let nodes = db.list_nodes(&domain_id).unwrap();
    assert_eq!(nodes.len(), 21, "合规图谱应完整落库");
}

#[tokio::test(flavor = "multi_thread")]
async fn build_gives_up_after_max_attempts() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("打回上限").unwrap();
    let store = Arc::new(GraphStore::new());
    let mut scripts = Vec::new();
    for _ in 0..MAX_BUILD_ATTEMPTS {
        scripts.push(submit_script(&invalid_graph()));
        scripts.push(done_script());
    }
    let adapter = Arc::new(ScriptAdapter::new(scripts));
    let agent = assemble_probe(adapter.clone(), store.clone()).await;
    let evidence = EvidenceStore::new();
    let session = cos::session::Session::new("test-build");
    let sink = test_sink(&db, &domain_id, &session);

    let ctx = StageContext {
        domain: "打回上限",
        workspace: ".",
        references: &[],
        brief: "",
        framework: "",
    };
    let inserted = run_build_stage(&agent, &sink, Stage::Build, &ctx, &evidence, "", &store).await;
    assert!(inserted.is_none(), "一直不合格就不该落库");
    assert_eq!(
        adapter.requests().len(),
        (MAX_BUILD_ATTEMPTS * 2) as usize,
        "重试次数必须有界（每版两次请求）"
    );
    assert!(db.list_nodes(&domain_id).unwrap().is_empty());
}

/// 用户提供的可读资料（指纹命中）可以锚定节点，且来源行复用 user 资料。
#[test]
fn user_reference_anchors_nodes_through_the_gate() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("用户资料").unwrap();
    db.persist_user_sources(
        &domain_id,
        &[UserSource {
            title: "用户讲义.pdf".to_string(),
            url: None,
            path: Some("references/01-用户讲义.md".to_string()),
            content_hash: "abc123".to_string(),
            snippet: "讲义开头".to_string(),
        }],
    )
    .unwrap();

    let store = store_with(valid_graph_with_source(Some("abc123")));
    let outcome = handle_build(&db, &domain_id, &store, "test-build#1", &[], None);
    assert!(
        matches!(outcome, BuildOutcome::Inserted(_)),
        "用户资料应能通过证据门槛"
    );

    let sources = db.list_sources(&domain_id).unwrap();
    assert_eq!(sources.len(), 1, "应复用摄取时落下的 user 来源行");
    assert_eq!(sources[0].imported_by, "user");
    assert_eq!(sources[0].content_hash.as_deref(), Some("abc123"));
}

/// 没有对应 user 资料时，同一个图谱会被证据门槛整块拒收。
#[test]
fn anchored_nodes_without_user_reference_are_rejected() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("无用户资料").unwrap();
    let store = store_with(valid_graph_with_source(Some("abc123")));
    let outcome = handle_build(&db, &domain_id, &store, "test-build#1", &[], None);
    match outcome {
        BuildOutcome::Rejected { kind, .. } => assert_eq!(kind, "证据门槛"),
        _ => panic!("没有用户资料时不应落库"),
    }
    assert!(db.list_nodes(&domain_id).unwrap().is_empty());
}

/// 教材模式：所有非根节点都带主教材 locator 时通过，并按前序落阅读序。
#[test]
fn textbook_coverage_passes_and_writes_preorder() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("xv6").unwrap();
    db.persist_user_sources(
        &domain_id,
        &[UserSource {
            title: "xv6 book".into(),
            url: None,
            path: Some("references/01-xv6-book.md".into()),
            content_hash: "abc123".into(),
            snippet: "第 1 章".into(),
        }],
    )
    .unwrap();

    let store = store_with(textbook_graph(false));
    let outcome = handle_build(&db, &domain_id, &store, "test-build#1", &[], Some("abc123"));
    assert!(
        matches!(outcome, BuildOutcome::Inserted(_)),
        "教材锚点齐全时应通过"
    );

    let labels: Vec<String> = db
        .list_nodes(&domain_id)
        .unwrap()
        .into_iter()
        .map(|node| node.label)
        .collect();
    assert_eq!(
        &labels[..5],
        &["测试域", "分支0", "叶0-0", "叶0-1", "叶0-2"],
        "教材模式阅读序是前序：章之后紧跟它的节"
    );
}

/// 教材覆盖只是提示：缺 locator 不再整块拒收（零基础课程会补教材没有的基础语法节点）。
#[test]
fn textbook_coverage_missing_locator_is_a_note_not_a_rejection() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("xv6").unwrap();
    db.persist_user_sources(
        &domain_id,
        &[UserSource {
            title: "xv6 book".into(),
            url: None,
            path: Some("references/01-xv6-book.md".into()),
            content_hash: "abc123".into(),
            snippet: "第 1 章".into(),
        }],
    )
    .unwrap();

    let store = store_with(textbook_graph(true));
    let outcome = handle_build(&db, &domain_id, &store, "test-build#1", &[], Some("abc123"));
    assert!(
        matches!(outcome, BuildOutcome::Inserted(_)),
        "教材锚点只提示，不应拒收"
    );
    assert!(
        !db.list_nodes(&domain_id).unwrap().is_empty(),
        "缺 locator 的图仍应落库"
    );
}

/// 教材模式的图夹具：5 个一级分支 + 每支 3 叶；`missing_locator` 让分支 2 缺 locator。
fn textbook_graph(missing_locator: bool) -> serde_json::Value {
    let locator = serde_json::json!([{"id":"S1","locator":"第 1 章"}]);
    let mut nodes = vec![serde_json::json!({
        "id": "R", "label": "测试域", "depth": 1, "evidence": "属推断待验"
    })];
    for b in 0..5 {
        let mut branch = serde_json::json!({
            "id": format!("B{b}"),
            "label": format!("分支{b}"),
            "parent": "R",
            "depth": 2,
            "tier": "学习",
            "evidence": "锚定依据"
        });
        if missing_locator && b == 2 {
            // 有来源、但 locator 为空：证据门槛能过，教材锚点提示应指出缺口。
            branch["sources"] = serde_json::json!([{"id":"S1","locator":""}]);
        } else {
            branch["sources"] = locator.clone();
        }
        nodes.push(branch);
        for i in 0..3 {
            nodes.push(serde_json::json!({
                "id": format!("L{b}-{i}"),
                "label": format!("叶{b}-{i}"),
                "parent": format!("B{b}"),
                "depth": 3,
                "tier": "学习",
                "evidence": "属推断待验",
                "sources": locator.clone()
            }));
        }
    }
    serde_json::json!({
        "nodes": nodes,
        "edges": [],
        "terms": [],
        "path": [],
        "sources": [{
            "id": "S1",
            "title": "xv6 book",
            "grade": "锚定",
            "fingerprint": "abc123"
        }]
    })
}
