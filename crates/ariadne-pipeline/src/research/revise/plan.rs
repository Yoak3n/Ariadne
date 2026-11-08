//! 修订 agent 的一轮：读图 / 规格 / 上一节 → 出改动清单 → 干跑校验。
//!
//! 只读：不写图、不写规格、不写会话树；用户预览确认后走 `apply_revision`。

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ariadne_agent::domain::{
    CourseRevisionStore, CourseRevisionSubmission, SubmitCourseRevisionTool,
};
use cos::{run_turn, UserMessage};
use serde::Serialize;

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::db::StateDb;
use crate::run::{emit_note, LlmSettings};

use super::apply::{apply_revision, DryRunReport};
use super::digest::revision_digest;
use super::task::revision_task;

/// 一次修订规划的全部输入。
pub struct ReviseParams {
    /// 领域行 id（同名课程靠它定位，不用需求名猜）。
    pub domain_id: String,
    /// 用户的学习需求原文（会话目录 / 会话 id 的稳定键）。
    pub domain: String,
    /// 用户这次提的修改要求（原文）。
    pub requirement: String,
    /// 状态库路径。
    pub db_path: PathBuf,
    /// 应用数据目录（`sessions/<slug>` 与 `chat-<slug>` 的父目录）。
    pub work_dir: PathBuf,
    /// 写前备份目录。
    pub backup_dir: PathBuf,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 取消标志。
    pub cancel: Option<Arc<AtomicBool>>,
}

/// 规划结果：改动清单 + 干跑报告（能不能应用、会碰到哪些上限）。
#[derive(Debug, Clone, Serialize)]
pub struct RevisionPlanResult {
    /// 改动清单（原样回给用户预览；应用时再传回来）。
    pub proposal: CourseRevisionSubmission,
    /// 干跑校验（不写库）。
    pub dry_run: DryRunReport,
}

/// 跑一轮修订规划；只读，不写库。
pub async fn plan_revision(params: ReviseParams) -> Result<RevisionPlanResult, String> {
    let db = StateDb::open(&params.db_path)?;
    let slug = crate::run::slugify_domain(&params.domain);
    let chat_dir = params.work_dir.join(format!("chat-{slug}"));
    let digest = revision_digest(&db, &params.domain_id, &chat_dir, &params.domain)?;
    let nodes = db.list_nodes(&params.domain_id)?;
    let node_count = nodes.len();
    let branch_count = nodes.iter().filter(|node| node.depth == 2).count();
    let task = revision_task(&params.requirement, &digest, node_count, branch_count);

    let store = Arc::new(CourseRevisionStore::new());
    let tools = AgentTools::none().with(Arc::new(SubmitCourseRevisionTool::new(store.clone())));
    let session_dir = crate::run::sessions_dir(&params.work_dir, &slug);
    std::fs::create_dir_all(&session_dir)
        .map_err(|e| format!("创建修订会话目录失败（{}）: {e}", session_dir.display()))?;
    let setup = AgentSetup {
        session_id: format!("revise-{slug}"),
        session_path: Some(session_dir.join("revise.jsonl").display().to_string()),
        session: None,
        role: "revise".into(),
        sections: crate::prompts::revision_sections(),
        tools,
        model: params.llm.model.clone(),
        max_tokens: 16384,
        write_nudge: None,
        adapter: params
            .llm
            .build_resilient_adapter(&format!("revise-{slug}")),
    };
    emit_note(
        "revise",
        "修订 agent 已装配：读图 / 规格 / 上一节正文".to_string(),
    );
    let (assembled, _tooling) = assemble_agent(setup).await.map_err(|e| e.to_string())?;

    let summary = run_turn(
        &assembled.agent,
        UserMessage::new(task.clone()),
        params.cancel.as_ref(),
    )
    .await;
    if let Some(error) = summary.error.clone() {
        emit_note("revise", format!("修订轮次失败（重试一次）: {error}"));
        let _ = run_turn(
            &assembled.agent,
            UserMessage::new(format!(
                "{task}\n\n（上一轮模型调用失败：{error}；请完整输出。）"
            )),
            params.cancel.as_ref(),
        )
        .await;
    }
    if !store.has_submission() {
        emit_note("revise", "模型没有提交改动清单，催一次".to_string());
        let _ = run_turn(
            &assembled.agent,
            UserMessage::new(format!(
                "{task}\n\n（刚才没有收到改动清单：必须调用 submit_course_revision 提交；\
                 如果确实改不了，传空改动 + notes 说明原因。）"
            )),
            params.cancel.as_ref(),
        )
        .await;
    }
    let proposal = store
        .take()
        .ok_or_else(|| "修订 agent 没有提交改动清单（可以再点一次生成方案）".to_string())?;
    for rejection in store.take_rejections() {
        emit_note("revise", format!("改动清单被拦：{rejection}"));
    }

    emit_note("revise", "方案已生成，正在干跑校验".to_string());
    let (_applied, report) =
        apply_revision(&db, &params.domain_id, &proposal, &params.backup_dir, true)?;
    if let Err(error) = assembled.finish().await {
        emit_note("revise", format!("修订会话收尾失败: {error}"));
    }

    Ok(RevisionPlanResult {
        proposal,
        dry_run: report,
    })
}
