//! 主干陪伴 agent（线②）：一轮对话 = 读状态 → 压摘要 → 跑一轮 → 沉淀回库。
//!
//! 上下文机制按总体设计 5.9：**不靠原始聊天记录**，靠四张表快照压成 digest。
//! 所以每轮都是自足的——连续性在库里，不在会话文件里。
//!
//! 会话落盘：每轮一个 JSONL（`runs/chat-<领域>/turn-NNNN.jsonl`）。
//! 不改写历史，也不跨轮续 seq（cos 的 `Session` 每次从 1 起），
//! 事实源因此保持追加语义。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cos::system_prompt::{PromptSection, PromptSections};
use cos::{
    assemble, finish_with, run_turn, AgentOptions, AgentRegistry, CreateAgentOptions, RunConfig,
    UserMessage,
};

use crate::chat::state_digest::{state_digest, DEFAULT_BUDGET};
use crate::chat::tools::{MarkPendingTool, PendingStore, ViewTreeTool};
use crate::db::StateDb;
use crate::llm::LlmSettings;
use crate::prompts;
use crate::store::CardStore;
use crate::tools::WriteCardTool;

#[cfg(test)]
mod tests;

/// 一轮对话的输入。
pub struct ChatRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 会话目录（每轮一个 JSONL）。
    pub session_dir: PathBuf,
    /// 用户这一轮说的话。
    pub message: String,
    /// LLM 设置。
    pub llm: LlmSettings,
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
    /// 工具轨迹（人读）。
    pub tool_trace: Vec<String>,
    /// 本轮注入的状态摘要（调试与前端展示用）。
    pub digest: String,
    /// 本轮会话文件路径。
    pub session_path: String,
    /// 会话不变量违规数（正常应为 0）。
    pub violations: usize,
    /// 阶段错误（如空正文、模型报错），无则 None。
    pub error: Option<String>,
}

impl ChatTurn {
    /// 四张表是否本轮有可指认的更新（设计验收口诀）。
    pub fn has_sediment(&self) -> bool {
        self.cards > 0 || self.pending > 0
    }
}

/// 跑一轮主干对话。
pub async fn chat_turn(req: ChatRequest) -> Result<ChatTurn, String> {
    // 1. 读状态：本轮上下文完全来自库
    let db = StateDb::open(&req.db_path).map_err(|e| format!("打开状态库失败: {e}"))?;
    let domain_id = db
        .resolve_domain_id(Some(&req.domain))
        .map_err(|e| e)?
        .ok_or_else(|| format!("状态库里没有领域「{}」", req.domain))?;
    let snap = db.snapshot(&domain_id).map_err(|e| e)?;
    let digest = state_digest(&snap, DEFAULT_BUDGET);

    // 2. 装配（零插件，与生成线同款）
    std::fs::create_dir_all(&req.session_dir).map_err(|e| format!("创建会话目录失败: {e}"))?;
    let session_path = next_session_path(&req.session_dir);
    let config = RunConfig {
        config_path: None,
        dump_config: false,
        session_id: format!("chat-{}", req.domain),
        prompt: None,
        session_path: Some(session_path.to_string_lossy().to_string()),
        cancel: None,
        llm: None,
        agent_llm: None,
        agent_driver: None,
        patch_files: Vec::new(),
    };
    let assembled = assemble(&config)
        .await
        .map_err(|e| format!("装配失败: {e}"))?;

    // 3. 主干工具面（设计 5.8 的授权切面）
    let cards = Arc::new(CardStore::new());
    let pending = Arc::new(PendingStore::new());
    let registry = assembled
        .root
        .get::<cos::tools::ToolRegistry>()
        .expect("刚装配");
    registry
        .register(Arc::new(WriteCardTool::new(cards.clone())))
        .map_err(|e| format!("注册 write_card 失败: {e}"))?;
    registry
        .register(Arc::new(ViewTreeTool::new(Arc::new(snap.clone()))))
        .map_err(|e| format!("注册 view_tree 失败: {e}"))?;
    registry
        .register(Arc::new(MarkPendingTool::new(pending.clone())))
        .map_err(|e| format!("注册 mark_pending 失败: {e}"))?;

    // 4. agent（角色 trunk）
    let agent = assembled
        .root
        .get::<AgentRegistry>()
        .expect("刚装配")
        .create(CreateAgentOptions {
            session_id: format!("chat-{}", req.domain),
            options: AgentOptions {
                provider: None,
                model: Some(req.llm.model.clone()),
                max_tokens: Some(16384),
                role: Some("trunk".into()),
            },
            adapter: Arc::new(req.llm.build_adapter()),
        })
        .await
        .map_err(|e| format!("创建 agent 失败: {e}"))?;

    // 5. 提示词段：core + 主干角色 + 本轮状态摘要
    assembled
        .root
        .get::<PromptSections>()
        .expect("刚装配")
        .replace(vec![
            section(prompts::CORE),
            section(prompts::TRUNK),
            PromptSection {
                name: "state".into(),
                text: digest.clone(),
            },
        ]);

    // 6. 跑一轮
    let summary = run_turn(&agent, UserMessage::new(req.message.clone()), None).await;
    let reply = summary.reply.clone();

    // 7. 沉淀回库（工具只收集，落库在这一步）
    let label_ids = label_index(&snap);
    let card_count = db
        .flush_cards(&domain_id, &cards.list(), &label_ids)
        .map_err(|e| format!("落卡失败: {e}"))?;
    let pending_count = flush_pending(&db, &domain_id, &pending, &label_ids)?;

    // 8. 行为信号：问过什么、落卡门槛拒收（判据不只在落下的卡上可见）
    let _ = db.record_signal(
        &domain_id,
        "question_asked",
        Some("trunk"),
        &truncate(&req.message, 120),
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
    for c in cards.list() {
        if c.reason == "用户标记" {
            let _ = db.record_signal(&domain_id, "user_mark", Some("落卡"), &c.concept, None);
        }
    }

    // 9. 收尾（不变量 + 会话落盘）
    let report = finish_with(&assembled, &agent, &config)
        .await
        .map_err(|e| format!("收尾失败: {e}"))?;

    Ok(ChatTurn {
        reply,
        cards: card_count,
        rejections: rejections.len(),
        pending: pending_count,
        tool_trace: summary.tool_trace.clone(),
        digest,
        session_path: session_path.to_string_lossy().to_string(),
        violations: report.violations.len(),
        error: summary.error.clone(),
    })
}

/// 把待补项落进 `path_entry`；返回落下的条数。
fn flush_pending(
    db: &StateDb,
    domain_id: &str,
    pending: &PendingStore,
    label_ids: &HashMap<String, String>,
) -> Result<usize, String> {
    let mut n = 0;
    for item in pending.list() {
        let node_row = item.node.as_deref().and_then(|l| label_ids.get(l).cloned());
        db.add_path_entry(domain_id, &item.kind, node_row.as_deref(), &item.note)?;
        n += 1;
    }
    Ok(n)
}

/// 标签 → 节点行 id（工具只认标签，落库要行 id）。
///
/// 除精确标签外，**一并登记 `父/子` 形式的键**：实测模型会把 `anchor_node`
/// 写成路径（`语言核心/函数`），只按精确标签解析会让这些卡落成无锚点。
/// 图上确实没有的标签仍留 NULL——不猜。
fn label_index(snap: &crate::db::Snapshot) -> HashMap<String, String> {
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

fn section((name, text): (&str, &str)) -> PromptSection {
    PromptSection {
        name: name.to_string(),
        text: text.to_string(),
    }
}

/// 本轮会话文件：`turn-NNNN.jsonl`（不改写历史，也不跨轮续 seq）。
fn next_session_path(dir: &Path) -> PathBuf {
    let n = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok()).count())
        .unwrap_or(0)
        + 1;
    dir.join(format!("turn-{n:04}.jsonl"))
}

fn truncate(text: &str, limit: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= limit {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(limit).collect::<String>())
    }
}
