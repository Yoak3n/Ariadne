//! 线③ 费曼检查闭环：**用户讲回来** → 对着 DAG 比对 → 缺的落成待补、错的记为信号。
//!
//! 闭环的每一步都可指认（硬约束在工具层，不靠提示词自觉）：
//! 1. **取邻域**：目标概念的组成部件 + 直接前置 + 卡片一句话（[`neighborhood`]，纯函数）；
//! 2. **跑一轮**：角色 `check`，唯一工具 `submit_verdict`；判定由 [`verdict::validate`]
//!    把关——只拒「写了但写错」，不拒「没写」；
//! 3. **落库**：缺的每块 → `path_entry(pending)`（线②那套待补机制，用户能勾掉）；
//!    有缺有错 → `behavior_signal(check_error, 费曼检查)`；判定「讲清了」→ 节点推到 `已检查`
//!    （[`persist`]，零 schema 变更——复用现有 11 张表）；
//! 4. **留痕**：一次检查一行，追加进 `runs/check-<领域>.jsonl`（事实源，`event_seq` 指它）。
//!
//! 与线②的分工：线② 讲给你听，线③ 听你讲。所以检查 agent **只比对、不补课**——
//! 一补课，「没讲到」就变成「被讲过了」，闭环失效。检查也**每次自足**：不沿用上一次的
//! 讲解做上下文，判定只对这一次的口述负责。

mod log;
mod neighborhood;
mod persist;
mod tool;
mod verdict;

#[cfg(test)]
mod tests;

pub use log::CheckLog;
pub use neighborhood::{build, Neighborhood};
pub use persist::PersistReport;
pub use verdict::{MissingItem, Verdict, WrongItem, VERDICTS};

use std::path::PathBuf;
use std::sync::Arc;

use cos::system_prompt::{PromptSection, PromptSections};
use cos::{
    assemble, finish_with, run_turn, AgentOptions, AgentRegistry, CreateAgentOptions, RunConfig,
    Session, UserMessage,
};

use crate::db::{NodeRow, StateDb};
use crate::llm::LlmSettings;
use crate::prompts;
use tool::SubmitVerdictTool;
use verdict::VerdictStore;

/// 一次检查的输入。
pub struct CheckRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 事实源路径（`runs/check-<领域>.jsonl`）。
    pub log_path: PathBuf,
    /// 目标概念：节点行 id 或节点原名（先按 id 精确匹配，再按原名）。
    pub node: String,
    /// 用户用自己的话讲的那一段。
    pub explanation: String,
    /// LLM 设置。
    pub llm: LlmSettings,
}

/// 一次检查的结果。
#[derive(Debug, Clone, serde::Serialize)]
pub struct CheckReport {
    /// 判定档位（模型没提交工具时为 `未提交`）。
    pub verdict: String,
    /// 讲到了的部件 / 前置。
    pub covered: Vec<String>,
    /// 没讲到的。
    pub missing: Vec<MissingItem>,
    /// 讲错的。
    pub wrong: Vec<WrongItem>,
    /// 一句建议。
    pub advice: Option<String>,
    /// 模型给用户的短回复。
    pub reply: String,
    /// 新落的待补条数。
    pub pending_created: usize,
    /// 因为已有同一条未解决待补而跳过的条数。
    pub pending_duplicate: usize,
    /// 落下的行为信号条数（含门槛拒收留痕）。
    pub signals: usize,
    /// 目标节点是否被推进到「已检查」。
    pub advanced: bool,
    /// 事实源文件路径。
    pub log_path: String,
    /// 本次记录在事实源里的行号。
    pub log_seq: String,
    /// 工具轨迹（人读）。
    pub tool_trace: Vec<String>,
    /// 会话不变量违规数（正常应为 0）。
    pub violations: usize,
    /// 阶段错误（模型报错 / 没给判定 / 落库失败），无则 None。
    pub error: Option<String>,
}

/// 跑一次费曼检查。
pub async fn check_turn(req: CheckRequest) -> Result<CheckReport, String> {
    // 1. 读状态 + 取邻域
    let db = StateDb::open(&req.db_path).map_err(|e| format!("打开状态库失败: {e}"))?;
    let domain_id = db
        .resolve_domain_id(Some(&req.domain))
        .map_err(|e| e)?
        .ok_or_else(|| format!("状态库里没有领域「{}」", req.domain))?;
    let snap = db.snapshot(&domain_id).map_err(|e| e)?;
    let target = resolve_node(&snap, &req.node)
        .cloned()
        .ok_or_else(|| format!("图上没有「{}」这个节点", req.node))?;
    let hood = neighborhood::build(&snap, &target.id)
        .ok_or_else(|| format!("建不出「{}」的检查邻域", target.label))?;

    // 2. 装配（零插件；检查自足，不落 cos 会话文件——事实源是我们自己的 JSONL）
    let session_id = format!("check-{}", req.domain);
    let _ = ariadne_agent::anchor();
    let config = RunConfig {
        config_path: None,
        dump_config: false,
        session_id: session_id.clone(),
        prompt: None,
        session_path: None,
        cancel: None,
        llm: None,
        agent_llm: None,
        agent_driver: Some(ariadne_agent::ARIADNE_LOOP_DRIVER_ID.to_string()),
        patch_files: Vec::new(),
    };
    let assembled = assemble(&config).await.map_err(|e| format!("装配失败: {e}"))?;

    // 3. 唯一工具：判定（门槛在工具层）
    let store = Arc::new(VerdictStore::new());
    assembled
        .root
        .get::<cos::tools::ToolRegistry>()
        .expect("刚装配")
        .register(Arc::new(SubmitVerdictTool::new(
            Arc::new(hood.known_labels()),
            store.clone(),
        )))
        .map_err(|e| format!("注册 submit_verdict 失败: {e}"))?;

    let agent = assembled
        .root
        .get::<AgentRegistry>()
        .expect("刚装配")
        .create(CreateAgentOptions {
            session: Some(Session::new(session_id.clone())),
            session_id: session_id.clone(),
            options: AgentOptions {
                provider: None,
                model: Some(req.llm.model.clone()),
                max_tokens: Some(8192),
                role: Some("check".into()),
            },
            adapter: Arc::new(req.llm.build_adapter()),
        })
        .await
        .map_err(|e| format!("创建 agent 失败: {e}"))?;

    assembled
        .root
        .get::<PromptSections>()
        .expect("刚装配")
        .replace(vec![
            section(prompts::CORE),
            section(prompts::CHECK),
            PromptSection {
                name: "neighborhood".into(),
                text: hood.render(),
            },
        ]);

    // 4. 跑一轮
    let summary = run_turn(&agent, UserMessage::new(ask(&req.explanation)), None).await;
    let reply = summary.reply.clone();
    let verdict = store.take();

    // 5. 事实源先落一行：判定缺失也要留痕，否则这次检查事后查不到
    let log_entry = CheckLog {
        domain: req.domain.clone(),
        node: target.label.clone(),
        node_id: target.id.clone(),
        explanation: req.explanation.trim().to_string(),
        verdict: verdict
            .as_ref()
            .map(|v| v.verdict.clone())
            .unwrap_or_else(|| "未提交".to_string()),
        covered: verdict.as_ref().map(|v| v.covered.clone()).unwrap_or_default(),
        missing: verdict.as_ref().map(|v| v.missing.clone()).unwrap_or_default(),
        wrong: verdict.as_ref().map(|v| v.wrong.clone()).unwrap_or_default(),
        advice: verdict.as_ref().and_then(|v| v.advice.clone()),
        created_at: log::now_iso(),
    };
    let log_seq = log::append(&req.log_path, &log_entry)
        .map_err(|e| format!("写检查事实源失败: {e}"))?;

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
    let report = finish_with(&assembled, &agent, &config)
        .await
        .map_err(|e| format!("收尾失败: {e}"))?;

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

fn section((name, text): (&str, &str)) -> PromptSection {
    PromptSection {
        name: name.to_string(),
        text: text.to_string(),
    }
}
