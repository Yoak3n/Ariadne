//! 主干陪伴 agent（线②）的一轮实现：读状态 → 压摘要 → 跑一轮 → 沉淀回库。
//!
//! 上下文机制按总体设计 5.9：**不靠原始聊天记录**，靠四张表快照压成 digest
//! （外加已折叠支线的摘要）。所以每轮都是自足的——连续性在库里，不在会话文件里。
//!
//! 会话落盘：每领域一个 `session.jsonl`，每轮「读出 → 续跑 → 写回」。
//! 支线要有多轮上下文，会话就必须跨轮活着（见 [`crate::chat::session`]）。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use cos::system_prompt::PromptSection;
use cos::{run_turn, Session, UserMessage};

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::chat::branch::folded_of;
use crate::chat::converge;
use crate::chat::learn;
use crate::chat::session::{load_session, session_id, session_path};
use crate::chat::state_digest::{state_digest, DEFAULT_BUDGET};
use crate::db::StateDb;
use crate::prompts;
use crate::run::{DeltaSink, LlmSettings};

use ariadne_agent::domain::{PendingItem, TermNote};

/// 一轮对话的输入。
pub struct ChatRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 会话目录（每领域一个 `session.jsonl`）。
    pub session_dir: PathBuf,
    /// 用户这一轮说的话。
    pub message: String,
    /// 在哪条支线里说（`None` = 主干）。
    pub branch: Option<String>,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 正文增量出口（桌面端转成 `chat://delta` 事件；`None` = 不转，CLI 就是这条）。
    pub on_delta: Option<DeltaSink>,
}

/// 一轮对话的结果（含沉淀计数，用于验收「四张表有可指认的更新」）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatTurn {
    /// 模型回复正文。
    pub reply: String,
    /// 本轮落下的卡片数。
    pub cards: usize,
    /// 被落卡门槛拒收的次数（审计痕迹）。
    pub rejections: usize,
    /// 本轮记下的待补项数。
    pub pending: usize,
    /// 本轮登记/更新的术语数（设计 5.7「术语表随聊更新」）。
    pub terms: usize,
    /// 工具轨迹（人读）。
    pub tool_trace: Vec<String>,
    /// 本轮注入的状态摘要（调试与前端展示用）。
    pub digest: String,
    /// 本轮会话文件路径。
    pub session_path: String,
    /// 本轮说话所在的分支（`None` = 主干）。
    pub branch: Option<String>,
    /// 本轮注入了几条已折叠支线的摘要（回流主干视野的那一段）。
    pub folded: usize,
    /// 会话不变量违规数（正常应为 0）。
    pub violations: usize,
    /// 本轮轮号（会话内全局单调；读不回会话日志时为 `None`）。
    ///
    /// 前端发完一轮要能聚焦新出现的轮卡片（ADR-0008），所以这里把轮号带出去——
    /// 轮号由驱动器分配，不能靠「上一轮 + 1」推。
    pub turn: Option<u32>,
    /// 会话日志读不动时的降级说明（此时从空会话开始）。
    pub session_warning: Option<String>,
    /// 库级拒收触发的自动纠正轮数（0 = 没发生；上限 1，防打转）。
    pub corrections: usize,
    /// 阶段错误（如空正文、模型报错），无则 None。
    pub error: Option<String>,
}

impl ChatTurn {
    /// 四张表是否本轮有可指认的更新（设计验收口诀）。
    pub fn has_sediment(&self) -> bool {
        self.cards > 0 || self.pending > 0 || self.terms > 0
    }
}

/// 跑一轮主干对话。
pub async fn chat_turn(req: ChatRequest) -> Result<ChatTurn, String> {
    // 1. 读状态：本轮上下文完全来自库（+ 会话里的已折叠支线）
    let db = StateDb::open(&req.db_path).map_err(|e| format!("打开状态库失败: {e}"))?;
    let domain_id = db
        .resolve_domain_id(Some(&req.domain))?
        .ok_or_else(|| format!("状态库里没有领域「{}」", req.domain))?;
    let snap = db.snapshot(&domain_id)?;

    // 2. 载入会话：日志坏了就从空会话开始，但把降级说明带出去（不静默）
    let (session, session_warning) = match load_session(&req.session_dir, &req.domain) {
        Ok(session) => (session, None),
        Err(warning) => (Session::new(session_id(&req.domain)), Some(warning)),
    };
    if let Some(branch) = req.branch.as_deref() {
        session
            .enter_branch(Some(branch))
            .map_err(|e| format!("进分支失败: {e}"))?;
    }

    // 主线学习：当前位置就是本节；支线不注入（它的上下文来自被分叉的对话本身）。
    let learn_anchor = if req.branch.is_none() {
        learn::current_anchor(&snap)
    } else {
        None
    };

    let folded = folded_of(&session.branch_tree());
    let mut digest = state_digest(&snap, &folded, DEFAULT_BUDGET);
    // 主线学习的「本轮要求」追加在摘要末尾紧邻用户消息——可执行清单放 system 段会被
    // 系统性无视，放这里才稳定生效（同 ask_section 的实测教训，见 AGENTS.md）。
    if learn_anchor.is_some() {
        digest.push_str(
            "\n（本轮在主线学习：按 spec 段的「讲什么」逐段推进，到验收点让用户复述确认）",
        );
    }

    // 3. 装配：工具面 + 提示词段（core + 主干角色 + 本轮状态摘要
    //    [+ 教学模式 + 规格 + 干级收束]）交给统一装配层
    std::fs::create_dir_all(&req.session_dir).map_err(|e| format!("创建会话目录失败: {e}"))?;
    let path = session_path(&req.session_dir);
    let mut sections = vec![
        prompts::section(prompts::CORE, prompts::ORDER_CORE),
        prompts::section(prompts::TRUNK, prompts::ORDER_ROLE),
        PromptSection::new("state", prompts::ORDER_RUNTIME, digest.clone()),
    ];
    if let Some(anchor) = &learn_anchor {
        sections.push(prompts::section(prompts::LEARN, prompts::ORDER_LEARN));
        // 规格每轮重注入：规格可能被编辑，成本仅 KB 级——随库刷新与 state 段同一模式。
        let spec_row = db
            .list_chapter_specs(&domain_id)
            .ok()
            .and_then(|specs| specs.into_iter().find(|s| s.node_id == anchor.node_id));
        let sources = db.sources_of_node(&anchor.node_id).unwrap_or_default();
        sections.push(PromptSection::new(
            "spec",
            prompts::ORDER_RUNTIME_SPEC,
            learn::spec_section(anchor, &snap, spec_row.as_ref(), &sources),
        ));
    }
    // 干级收束文本：当前主线的上下文（模型视野的地板在 driver 侧，见 driver::context）。
    if let Some(text) = converge::latest_text(&session) {
        sections.push(PromptSection::new(
            "converge",
            prompts::ORDER_RUNTIME_CONVERGE,
            format!("# 本节收束（上一段学习留下的；接着它继续）\n{text}"),
        ));
    }
    let setup = AgentSetup {
        session_id: session_id(&req.domain),
        session_path: Some(path.to_string_lossy().to_string()),
        // 带上载入的会话：支线游标随之恢复
        session: Some(session.clone()),
        role: "trunk".into(),
        // 段序显式：纪律 10 / 角色 20 / 教学模式 30（主线学习）/
        //   状态摘要 40 / 规格 41 / 收束 42
        sections,
        // 设计 5.8 的授权切面：下钻 + 落卡 + 待补 + 术语
        tools: AgentTools::companion(Some(Arc::new(snap.clone()))),
        model: req.llm.model.clone(),
        max_tokens: 16384,
        // 有 sink 就包一层：正文逐段转给宿主（线② 的逐字上屏），分片照旧给驱动器
        adapter: req
            .llm
            .build_streaming_adapter(&session_id(&req.domain), req.on_delta.clone()),
    };
    let (assembled, tooling) = assemble_agent(setup).await?;
    let agent = assembled.agent.clone();
    let cards = tooling.cards.clone();
    let pending = tooling.pending.clone();
    let terms = tooling.terms.clone();

    // 4. 跑一轮
    let summary = run_turn(&agent, UserMessage::new(req.message.clone()), None).await;
    let reply = summary.reply.clone();

    // 5. 沉淀回库（工具只收集，落库在这一步）——支线里的沉淀同样回流到同一个库
    let label_ids = label_index(&snap);
    let flush = db
        .flush_cards(&domain_id, &cards.list(), &label_ids)
        .map_err(|e| format!("落卡失败: {e}"))?;
    let mut card_count = flush.inserted;
    let mut pending_count = flush_pending(&db, &domain_id, &pending.list(), &label_ids)?;
    let mut term_count = flush_terms(&db, &domain_id, &terms.list())?;

    // 5b. 库级拒收自动纠正（上限 1 轮）：把「哪几条没落上、为什么」喂回去让模型改。
    // 驱动支持一轮接一轮，这里就是再跑一次 run_turn；新一轮的沉淀同样轮末落库。
    let mut reply = reply;
    let mut corrections = 0usize;
    if !flush.skipped.is_empty() {
        let fix = format!(
            "【修正】以下沉淀未落库（库内已有同概念活跃卡）：{}。请改用更新既有概念的路径，\
             或换一个准确的概念名后重新调用 write_card；若确实无法落，请在回复里说明。",
            flush.skipped.join("、")
        );
        let (cards_before, pending_before, terms_before) =
            (cards.list().len(), pending.list().len(), terms.list().len());
        let second = run_turn(&agent, UserMessage::new(fix), None).await;
        corrections = 1;
        let cards_now = cards.list();
        let again = db
            .flush_cards(&domain_id, &cards_now[cards_before..], &label_ids)
            .map_err(|e| format!("落卡失败: {e}"))?;
        card_count += again.inserted;
        pending_count += flush_pending(
            &db,
            &domain_id,
            &pending.list()[pending_before..],
            &label_ids,
        )?;
        term_count += flush_terms(&db, &domain_id, &terms.list()[terms_before..])?;
        if !second.reply.trim().is_empty() {
            reply = format!("{reply}\n\n【修正】{}", second.reply.trim());
        }
    }

    // 9. 行为信号：问过什么、落卡门槛拒收（判据不只在落下的卡上可见）
    let asked = match req.branch.as_deref() {
        Some(branch) => format!("[支线 {branch}] {}", req.message),
        None => req.message.clone(),
    };
    let _ = db.record_signal(
        &domain_id,
        "question_asked",
        Some("trunk"),
        &truncate(&asked, 120),
        None,
    );
    let rejections = cards.rejections();
    for r in &rejections {
        let _ = db.record_signal(
            &domain_id,
            "check_error",
            Some("落卡门槛"),
            &format!("{} — {}（{}）", r.concept, r.detail, r.code),
            None,
        );
    }
    // 库级去重（跨轮重复落卡）：工具层查重只管本轮内存，被唯一索引拦下的同样要留痕
    for concept in &flush.skipped {
        let _ = db.record_signal(
            &domain_id,
            "check_error",
            Some("落卡门槛"),
            &format!("{concept} — 库内已有同概念活跃卡（库级去重，未重复落卡）"),
            None,
        );
    }
    for c in cards.list() {
        if c.reason == "用户标记" {
            let _ = db.record_signal(&domain_id, "user_mark", Some("落卡"), &c.concept, None);
        }
    }

    // 10. 收尾（不变量 + 会话落盘 + 重放校验）
    let report = assembled.finish().await?;

    // 11. 本轮轮号：收尾已把会话落盘，直接读回来（驱动器分配的号不能凭空推）
    let turn = load_session(&req.session_dir, &req.domain)
        .ok()
        .map(|session| session.last_turn())
        .filter(|turn| *turn > 0);

    Ok(ChatTurn {
        reply,
        cards: card_count,
        rejections: rejections.len(),
        pending: pending_count,
        terms: term_count,
        tool_trace: summary.tool_trace.clone(),
        digest,
        session_path: path.to_string_lossy().to_string(),
        branch: req.branch,
        folded: folded.len(),
        violations: report.violations.len(),
        turn,
        corrections,
        session_warning,
        error: summary.error.clone(),
    })
}

/// 把待补项落进 `path_entry`；返回落下的条数（收 `&[PendingItem]`：纠正轮只落新增段）。
fn flush_pending(
    db: &StateDb,
    domain_id: &str,
    pending: &[PendingItem],
    label_ids: &HashMap<String, String>,
) -> Result<usize, String> {
    let mut n = 0;
    for item in pending {
        let node_row = item.node.as_deref().and_then(|l| label_ids.get(l).cloned());
        db.add_path_entry(domain_id, &item.kind, node_row.as_deref(), &item.note)?;
        n += 1;
    }
    Ok(n)
}

/// 把术语更新落进 `term` 表（登记新词 / 升级等级 / 补一句话解释）；返回落下的条数。
///
/// 术语按名字 upsert：图里已有的词升等级，图里没有的词（聊出来的）当场登记。
/// 收 `&[TermNote]`：纠正轮只落新增段。
fn flush_terms(db: &StateDb, domain_id: &str, terms: &[TermNote]) -> Result<usize, String> {
    let mut n = 0;
    for note in terms {
        db.upsert_term(
            domain_id,
            &note.term,
            &note.familiarity,
            note.definition.as_deref(),
        )?;
        n += 1;
    }
    Ok(n)
}

/// 标签 → 节点行 id（工具只认标签，落库要行 id）。
///
/// 除精确标签外，**一并登记 `父/子` 形式的键**：实测模型会把 `anchor_node`
/// 写成路径（`语言核心/函数`），只按精确标签解析会让这些卡落成无锚点。
/// 图上确实没有的标签仍留 NULL——不猜。
///
/// 可见性 `pub(super)`：本文件之外只有单测要用（见 `trunk/mod.rs`）。
pub(super) fn label_index(snap: &crate::db::Snapshot) -> HashMap<String, String> {
    let mut index: HashMap<String, String> = snap
        .nodes
        .iter()
        .map(|n| (n.label.clone(), n.id.clone()))
        .collect();
    for node in &snap.nodes {
        let Some(parent) = node
            .parent_id
            .as_deref()
            .and_then(|pid| snap.nodes.iter().find(|n| n.id == pid))
        else {
            continue;
        };
        index.insert(format!("{}/{}", parent.label, node.label), node.id.clone());
    }
    index
}

/// 可见性 `pub(super)`：本文件之外只有单测要用（见 `trunk/mod.rs`）。
pub(super) fn truncate(text: &str, limit: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= limit {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(limit).collect::<String>())
    }
}
