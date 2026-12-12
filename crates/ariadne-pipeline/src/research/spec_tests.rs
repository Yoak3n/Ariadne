//! P3 分章规格的整合测试：**不接真 LLM**（提交型适配器）。
//!
//! 验收两件事：
//! 1. 同形 / 有序 / 层级分明——提交的规格按图谱重算校验后落库，全部节点覆盖；
//! 2. 证据门槛——`evidence_ids` 引用未真抓过的来源整条拒收（留痕 + 覆盖率缺口）。

use std::sync::Arc;

use ariadne_agent::domain::{normalize_url, FetchRecord};
use ariadne_agent::domain::{ChapterSpecStore, SubmitChapterSpecTool};
use cos::llm::{ChunkDelta, LlmAdapter, LlmRequest, LlmStream, StreamChunk, ToolCall};
use futures::stream;

use super::spec::{run_spec_stage_for, SpecScope};
use super::turn::StageSink;
use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::db::tests_fixture::sample_spec;
use crate::db::StateDb;

/// 提交型适配器：首轮回 `submit_chapter_spec` 工具调用，工具结果回流后回文本。
struct SubmittingAdapter {
    arguments: String,
}

impl LlmAdapter for SubmittingAdapter {
    fn id(&self) -> &str {
        "spec-script"
    }

    fn stream(&self, request: &LlmRequest) -> LlmStream {
        let last_is_tool = matches!(request.messages.last(), Some(cos::llm::Message::Tool(_)));
        let chunks: Vec<Result<StreamChunk, cos::llm::LlmError>> = if last_is_tool {
            vec![Ok(StreamChunk::text("规格已提交。"))]
        } else {
            vec![Ok(StreamChunk {
                delta: ChunkDelta::ToolUse {
                    call: ToolCall {
                        call_id: "c1".to_string(),
                        name: "submit_chapter_spec".to_string(),
                        arguments: self.arguments.clone(),
                    },
                },
                usage: None,
            })]
        };
        Box::pin(stream::iter(chunks))
    }
}

/// 落一份样例图谱；`fetched` 控制来源是否带抓取指纹。
fn seeded(
    fetched: bool,
) -> (
    StateDb,
    String,
    std::collections::HashMap<String, String>,
    String,
) {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("规格域").unwrap();
    let url = "https://docs.python.org/3/tutorial/";
    let records = if fetched {
        vec![FetchRecord {
            requested: url.to_string(),
            url: url.to_string(),
            title: "Python Tutorial".to_string(),
            content_hash: "hash-1".to_string(),
            snippet: "目录…".to_string(),
            chars: 1200,
            truncated: false,
        }]
    } else {
        Vec::new()
    };
    let inserted = db
        .insert_graph_with_fetch(&domain_id, &sample_spec(), "gen", &records)
        .unwrap();
    let source_id = db.list_sources(&domain_id).unwrap()[0].id.clone();
    (db, domain_id, inserted.label_ids, source_id)
}

/// 组三节点规格（R/A/B 全覆）。
fn submission_json(labels: &std::collections::HashMap<String, String>, source_id: &str) -> String {
    let root = &labels["Python 入门"];
    let base = &labels["语言基础"];
    let stdlib = &labels["标准库"];
    serde_json::json!({
        "specs": [
            {
                "node_id": root, "role": "章", "order_index": 0,
                "objectives": ["能说出这片知识域的边界"],
                "scope_out": ["不展开各分支细节"],
                "acceptance": ["能画出三层骨架"],
                "prereqs": [], "terms": [], "evidence_ids": []
            },
            {
                "node_id": base, "role": "节", "order_index": 1,
                "objectives": ["能说清语言基础覆盖什么"],
                "acceptance": ["能复述基础清单"],
                "prereqs": [], "terms": ["venv", "pip"], "evidence_ids": [source_id]
            },
            {
                "node_id": stdlib, "role": "节", "order_index": 2,
                "objectives": ["能区分标准库的分层"],
                "acceptance": ["能举出三类标准库"],
                "prereqs": [base], "terms": [], "evidence_ids": []
            }
        ]
    })
    .to_string()
}

/// 跑一次规格阶段：工具与阶段共用同一个 store（生产接线同款）。
async fn run_stage_scope(
    db: &StateDb,
    domain_id: &str,
    arguments: String,
    store: Arc<ChapterSpecStore>,
    scope: SpecScope<'_>,
) -> super::spec::SpecOutcome {
    let adapter = Arc::new(SubmittingAdapter { arguments });
    let setup = AgentSetup {
        session_id: "gen-spec-test".to_string(),
        session_path: None,
        session: None,
        role: "gen".to_string(),
        sections: vec![crate::prompts::section(
            crate::prompts::CORE,
            crate::prompts::ORDER_CORE,
        )],
        tools: AgentTools::none().with(Arc::new(SubmitChapterSpecTool::new(store.clone()))),
        model: "mock".to_string(),
        max_tokens: 512,
        adapter,
    };
    let (assembled, _) = assemble_agent(setup).await.expect("装配应成功");
    let session = cos::session::Session::new("test-spec");
    let sink = StageSink {
        db,
        domain_id,
        session_id: "test-spec",
        session: &session,
        cancel: None,
    };
    run_spec_stage_for(
        &assembled.agent,
        db,
        domain_id,
        &store,
        &sink,
        "规格测试",
        "",
        scope,
    )
    .await
    .expect("阶段应跑完")
}

/// 全图范围（原测试的默认口径）。
async fn run_stage_with_store(
    db: &StateDb,
    domain_id: &str,
    arguments: String,
    store: Arc<ChapterSpecStore>,
) -> super::spec::SpecOutcome {
    run_stage_scope(db, domain_id, arguments, store, SpecScope::All).await
}

/// 空图不是成功：规格阶段没有输入时要把 graph_empty 带出来，由编排层记 fatal。
#[tokio::test(flavor = "multi_thread")]
async fn empty_graph_is_not_a_success() {
    let db = StateDb::open_in_memory().unwrap();
    let domain_id = db.ensure_domain("空规格域").unwrap();
    let store = Arc::new(ChapterSpecStore::new());
    let outcome = run_stage_with_store(&db, &domain_id, "{}".to_string(), store).await;

    assert!(outcome.graph_empty, "空图应标记 graph_empty");
    assert_eq!(outcome.accepted, 0);
    assert_eq!(outcome.rejected, 0);
    assert_eq!(outcome.missing, 0);
}

/// 全绿路径：三条规格落库且与图谱对齐（角色/序号/前置/证据）。
#[tokio::test(flavor = "multi_thread")]
async fn specs_are_flushed_and_aligned_with_graph() {
    let (db, domain_id, labels, source_id) = seeded(true);
    let store = Arc::new(ChapterSpecStore::new());
    let outcome =
        run_stage_with_store(&db, &domain_id, submission_json(&labels, &source_id), store).await;

    assert_eq!(outcome.accepted, 3, "三条规格都应落库");
    assert_eq!(outcome.rejected, 0);
    assert_eq!(outcome.missing, 0, "全部节点应覆盖");

    let specs = db.list_chapter_specs(&domain_id).unwrap();
    assert_eq!(specs.len(), 3);
    assert_eq!(specs[0].role, "章");
    assert_eq!(specs[0].order_index, 0);
    assert_eq!(specs[1].order_index, 1);
    assert_eq!(
        specs[1].evidence_ids,
        vec![source_id.clone()],
        "证据应存已抓来源"
    );
    assert_eq!(specs[1].terms.len(), 2);
    assert_eq!(
        specs[2].prereqs,
        vec![labels["语言基础"].clone()],
        "前置应来自依赖边"
    );
}

/// 证据门槛：未真抓过的来源写进 evidence_ids → 整条拒收 + 留痕 + 覆盖率缺口。
#[tokio::test(flavor = "multi_thread")]
async fn unfetched_evidence_is_rejected() {
    let (db, domain_id, labels, source_id) = seeded(false);
    let store = Arc::new(ChapterSpecStore::new());
    let outcome =
        run_stage_with_store(&db, &domain_id, submission_json(&labels, &source_id), store).await;

    assert_eq!(outcome.rejected, 1, "引用未抓来源的规格应拒收");
    assert_eq!(outcome.missing, 1, "被拒节点应计入未覆盖");
    let signals = db.list_signals(&domain_id).unwrap();
    assert!(
        signals
            .iter()
            .any(|s| s.category.as_deref() == Some("规格门槛")
                && s.detail.as_deref().is_some_and(|d| d.contains("未真抓过"))),
        "{signals:?}"
    );
}

/// URL 归一化兜底：来源命中以「请求 URL 或最终 URL」任一为准（这里顺带钉住测试夹具形状）。
#[test]
fn fixture_url_normalizes_consistently() {
    assert_eq!(
        normalize_url("https://docs.python.org/3/tutorial/"),
        normalize_url("https://docs.python.org/3/tutorial")
    );
}

/// 已有规格的节点不在补规格范围里：只补缺的，旧规格不被覆盖。
#[tokio::test]
async fn missing_scope_only_fills_uncovered_nodes() {
    let (db, domain_id, labels, source_id) = seeded(true);
    let root = labels["Python 入门"].clone();
    db.upsert_chapter_spec(
        &domain_id,
        &crate::db::ChapterSpecInput {
            node_id: root.clone(),
            role: "章".to_string(),
            order_index: 0,
            objectives: vec!["原有目标".to_string()],
            scope_in: vec![],
            scope_out: vec![],
            prereqs: vec![],
            terms: vec![],
            evidence_ids: vec![],
            length_budget: None,
            acceptance: vec!["原有验收".to_string()],
            status: "ready".to_string(),
        },
    )
    .unwrap();
    let mut submission: serde_json::Value =
        serde_json::from_str(&submission_json(&labels, &source_id)).unwrap();
    submission["specs"].as_array_mut().unwrap().remove(0);

    let store = Arc::new(ChapterSpecStore::new());
    let outcome = run_stage_scope(
        &db,
        &domain_id,
        submission.to_string(),
        store,
        SpecScope::Missing,
    )
    .await;
    assert_eq!(outcome.accepted, 2, "只补两个缺规格节点");
    assert_eq!(outcome.rejected, 0);
    assert_eq!(outcome.missing, 0);
    let specs = db.list_chapter_specs(&domain_id).unwrap();
    let root_spec = specs.iter().find(|spec| spec.node_id == root).unwrap();
    assert_eq!(root_spec.objectives, vec!["原有目标".to_string()]);
}

/// 范围外的提交被拒（不会静默覆盖已有规格）。
#[tokio::test]
async fn out_of_scope_submission_is_rejected() {
    let (db, domain_id, labels, source_id) = seeded(true);
    let root = labels["Python 入门"].clone();
    db.upsert_chapter_spec(
        &domain_id,
        &crate::db::ChapterSpecInput {
            node_id: root.clone(),
            role: "章".to_string(),
            order_index: 0,
            objectives: vec!["原有目标".to_string()],
            scope_in: vec![],
            scope_out: vec![],
            prereqs: vec![],
            terms: vec![],
            evidence_ids: vec![],
            length_budget: None,
            acceptance: vec!["原有验收".to_string()],
            status: "ready".to_string(),
        },
    )
    .unwrap();
    let store = Arc::new(ChapterSpecStore::new());
    let outcome = run_stage_scope(
        &db,
        &domain_id,
        submission_json(&labels, &source_id),
        store,
        SpecScope::Missing,
    )
    .await;
    assert_eq!(outcome.accepted, 2, "范围外节点不接受");
    assert_eq!(outcome.rejected, 1);
    assert!(
        outcome
            .rejections
            .iter()
            .any(|reason| reason.contains("不在本轮范围")),
        "拒收理由要说清范围：{:?}",
        outcome.rejections
    );
    let specs = db.list_chapter_specs(&domain_id).unwrap();
    let root_spec = specs.iter().find(|spec| spec.node_id == root).unwrap();
    assert_eq!(root_spec.objectives, vec!["原有目标".to_string()]);
}
