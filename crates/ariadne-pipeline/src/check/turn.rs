//! 线③ 的一轮实现：取邻域 → 装配 → 跑一轮 → 落事实源 → 落库 → 收尾。

use std::collections::HashSet;
use std::sync::Arc;

use cos::system_prompt::PromptSection;
use cos::{run_turn, UserMessage};

use ariadne_agent::domain::{SubmitVerdictTool, VerdictStore};
use ariadne_agent::toolbox::Toolbox;
use ariadne_agent::tools::fs::Workspace;
use ariadne_agent::tools::web::WebClient;

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::check::log::{self, CheckLog};
use crate::check::materials;
use crate::check::neighborhood;
use crate::check::persist::{self, PersistReport};
use crate::check::types::{CheckReport, CheckRequest};
use crate::db::{NodeRow, StateDb};
use crate::prompts;

/// 跑一次费曼检查。
pub async fn check_turn(req: CheckRequest) -> Result<CheckReport, String> {
    // 1. 读状态 + 取邻域
    let db = StateDb::open(&req.db_path).map_err(|e| format!("打开状态库失败: {e}"))?;
    let domain_id = db
        .resolve_domain_id(Some(&req.domain))?
        .ok_or_else(|| format!("状态库里没有领域「{}」", req.domain))?;
    let snap = db.snapshot(&domain_id)?;
    let target = resolve_node(&snap, &req.node)
        .cloned()
        .ok_or_else(|| format!("图上没有「{}」这个节点", req.node))?;
    let hood = neighborhood::build(&snap, &target.id)
        .ok_or_else(|| format!("建不出「{}」的检查邻域", target.label))?;

    // 材料根：与线② 同一套路径解析（课程目录 / 研究资料工作区）。
    let base = req
        .db_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let course_dir = db.domain_course_dir(&domain_id).ok().flatten();
    let paths = crate::run::resolve_course_paths(
        base,
        &req.domain,
        course_dir.as_deref().map(std::path::Path::new),
    );
    let workspace = (course_dir.is_some() || paths.research.exists())
        .then(|| Workspace::new_free(paths.fs_root.clone()));
    let material = materials::build(&db, &domain_id, &hood)?;

    // 2. 装配（零插件；检查自足，不落 cos 会话文件——事实源是我们自己的 JSONL）
    //    课程键是学习需求提示词，内部 id 用 slug，避免超长 header。
    let session_id = format!("check-{}", crate::run::slugify_domain(&req.domain));
    // 唯一判定工具（门槛在工具层）；材料只读（read_file / search_text / list_dir / glob）。
    let store = Arc::new(VerdictStore::new());
    let known: Arc<HashSet<String>> = Arc::new(hood.known_labels());
    let mut tools = AgentTools::none().with(Arc::new(SubmitVerdictTool::new(
        known.clone(),
        store.clone(),
    )));
    if let Some(ws) = workspace {
        let toolbox = Toolbox::with_web(ws, WebClient::new());
        for tool in toolbox.fs_read_only() {
            tools = tools.with(tool);
        }
    }
    let setup = AgentSetup {
        session_id: session_id.clone(),
        session_path: None,
        session: None,
        role: "check".into(),
        // 段序显式：纪律 10 / 角色 20 / 邻域 40 / 材料 41
        sections: vec![
            prompts::section(prompts::CORE, prompts::ORDER_CORE),
            prompts::section(prompts::CHECK, prompts::ORDER_ROLE),
            PromptSection::new("neighborhood", prompts::ORDER_RUNTIME, hood.render()),
            PromptSection::new(
                "materials",
                prompts::ORDER_RUNTIME + 1,
                material.render(&paths),
            ),
        ],
        tools,
        model: req.llm.model.clone(),
        max_tokens: 8192,
        write_nudge: None,
        adapter: req.llm.build_resilient_adapter(&session_id),
    };
    let (assembled, _tooling) = assemble_agent(setup).await?;
    let agent = assembled.agent.clone();

    // 4. 跑一轮
    let summary = run_turn(&agent, UserMessage::new(ask(&req.explanation)), None).await;
    let reply = summary.reply.clone();
    let verdict = store.take();

    // 5. 事实源先落一行：判定缺失也要留痕，否则这次检查事后查不到
    let log_entry = CheckLog {
        v: log::CHECK_LOG_VERSION,
        domain: req.domain.clone(),
        node: target.label.clone(),
        node_id: target.id.clone(),
        explanation: req.explanation.trim().to_string(),
        verdict: verdict
            .as_ref()
            .map(|v| v.verdict.clone())
            .unwrap_or_else(|| "未提交".to_string()),
        covered: verdict
            .as_ref()
            .map(|v| v.covered.clone())
            .unwrap_or_default(),
        missing: verdict
            .as_ref()
            .map(|v| v.missing.clone())
            .unwrap_or_default(),
        wrong: verdict
            .as_ref()
            .map(|v| v.wrong.clone())
            .unwrap_or_default(),
        advice: verdict.as_ref().and_then(|v| v.advice.clone()),
        created_at: log::now_iso(),
    };
    let log_seq =
        log::append(&req.log_path, &log_entry).map_err(|e| format!("写检查事实源失败: {e}"))?;

    // 6. 落库（缺 → 待补；有缺有错 → 信号；讲清了 → 生命周期）
    let mut errors: Vec<String> = Vec::new();
    let mut persisted = PersistReport::default();
    if let Some(v) = &verdict {
        match persist::persist(&db, &domain_id, &target.id, v, &log_seq) {
            Ok(report) => persisted = report,
            Err(e) => errors.push(format!("落库失败: {e}")),
        }
    }
    let rejections = store.rejections();
    let mut signals = persisted.signals;
    if !rejections.is_empty() {
        match persist::record_rejections(&db, &domain_id, &rejections, &log_seq) {
            Ok(n) => signals += n,
            Err(e) => errors.push(format!("记门槛拒收失败: {e}")),
        }
    }

    // 7. 收尾（不变量 + 卸载）
    let report = assembled.finish().await?;

    // 8. 判定缺失是**可恢复的**阶段错误，不回滚已落的事实源
    let error = match summary.error.clone() {
        Some(e) => Some(e),
        None if verdict.is_none() => {
            Some("模型没有调用 submit_verdict，这次没有判定（事实源已留痕）".to_string())
        }
        None => None,
    };
    let error = match (error, errors.is_empty()) {
        (None, true) => None,
        (None, false) => Some(errors.join("；")),
        (Some(e), true) => Some(e),
        (Some(e), false) => Some(format!("{e}；{}", errors.join("；"))),
    };

    Ok(CheckReport {
        verdict: log_entry.verdict,
        covered: log_entry.covered,
        missing: log_entry.missing,
        wrong: log_entry.wrong,
        advice: log_entry.advice,
        reply,
        pending_created: persisted.pending_created,
        pending_duplicate: persisted.pending_duplicate,
        signals,
        advanced: persisted.advanced,
        log_path: req.log_path.to_string_lossy().to_string(),
        log_seq,
        tool_trace: summary.tool_trace.clone(),
        violations: report.violations.len(),
        error,
    })
}

/// 目标概念：先按行 id 精确匹配，再按原名（图标/命令行两种入口都方便）。
pub fn resolve_node<'a>(snap: &'a crate::db::Snapshot, key: &str) -> Option<&'a NodeRow> {
    let key = key.trim();
    snap.nodes
        .iter()
        .find(|n| n.id == key)
        .or_else(|| snap.nodes.iter().find(|n| n.label == key))
}

/// 本轮用户消息：把口述交进去，标题只是给模型定位（判定以工具调用为准）。
fn ask(explanation: &str) -> String {
    format!("【我的复述·请检查】\n{}", explanation.trim())
}
