//! 增量补规格：只给缺规格 / 指定节点跑一轮分章规格。
//!
//! 与生成线 `spec` 阶段共用同一套任务消息与校验；区别只是范围收窄、独立入口，
//! 供工作台「补规格」与新增节点后使用。会话单独一个 `spec-fill.jsonl`，不覆盖阶段会话。

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ariadne_agent::domain::{ChapterSpecStore, SubmitChapterSpecTool};
use serde::Serialize;

use super::spec::{run_spec_stage_for, SpecScope};
use super::stage_agent::{AgentOpener, StageAgents};
use super::turn::StageSink;
use crate::assemble::AgentTools;
use crate::db::StateDb;
use crate::run::{emit_note, slugify_domain, LlmSettings, Stage};

/// 补规格的输入。
pub struct SpecFillParams {
    /// 领域行 id。
    pub domain_id: String,
    /// 用户需求原文（会话目录 slug）。
    pub domain: String,
    /// 状态库路径。
    pub db_path: PathBuf,
    /// 应用数据目录（`sessions/<slug>` 的父目录）。
    pub work_dir: PathBuf,
    /// 指定节点 id；空 = 只补缺规格的节点。
    pub node_ids: Vec<String>,
    /// 澄清 brief（可空）。
    pub brief: Option<String>,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 取消标志。
    pub cancel: Option<Arc<AtomicBool>>,
}

/// 补规格的结果。
#[derive(Debug, Clone, Serialize)]
pub struct SpecFillReport {
    /// 落库条数。
    pub accepted: usize,
    /// 拒收条数。
    pub rejected: usize,
    /// 仍未覆盖的节点 id。
    pub missing_node_ids: Vec<String>,
    /// 逐条拒收说明。
    pub rejections: Vec<String>,
    /// 图谱为空。
    pub graph_empty: bool,
}

/// 跑一轮补规格；范围为空时不发 LLM 调用。
pub async fn fill_specs(params: SpecFillParams) -> Result<SpecFillReport, String> {
    let db = StateDb::open(&params.db_path)?;
    if db
        .domain_name(&params.domain_id)
        .map_err(|e| format!("查领域失败: {e}"))?
        .is_none()
    {
        return Err(format!("领域行不存在：{}", params.domain_id));
    }
    let title = db
        .domain_name(&params.domain_id)?
        .unwrap_or_else(|| params.domain.clone());
    let slug = slugify_domain(&params.domain);
    let work_dir = params.work_dir.display().to_string();

    let store = Arc::new(ChapterSpecStore::new());
    let tools = AgentTools::none().with(Arc::new(SubmitChapterSpecTool::new(store.clone())));
    let agents = StageAgents::new(
        &work_dir,
        &slug,
        tools,
        params
            .llm
            .build_resilient_adapter(&format!("spec-fill-{slug}")),
        params.llm.model.clone(),
        65536,
    )?;
    let stage_agent = agents.open(Stage::Spec, "spec-fill").await?;
    let sink = StageSink {
        db: &db,
        domain_id: &params.domain_id,
        session_id: stage_agent.session_id(),
        session: stage_agent.agent().session(),
        cancel: params.cancel.clone(),
    };
    let ids: Vec<String> = params
        .node_ids
        .iter()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    let scope = if ids.is_empty() {
        SpecScope::Missing
    } else {
        SpecScope::Only(&ids)
    };
    emit_note(
        "spec",
        if ids.is_empty() {
            "补规格：缺规格的节点".to_string()
        } else {
            format!("补规格：指定 {} 个节点", ids.len())
        },
    );
    let outcome = run_spec_stage_for(
        stage_agent.agent(),
        &db,
        &params.domain_id,
        &store,
        &sink,
        &title,
        params.brief.as_deref().unwrap_or(""),
        scope,
    )
    .await?;
    stage_agent.finish().await?;
    Ok(SpecFillReport {
        accepted: outcome.accepted,
        rejected: outcome.rejected,
        missing_node_ids: outcome.missing_node_ids,
        rejections: outcome.rejections,
        graph_empty: outcome.graph_empty,
    })
}
