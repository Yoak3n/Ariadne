//! 主线学习的两条命令：开始某一节 / 推进下一节。
//!
//! 两者同一条流水线：**收束（若本节有互动）→ 定位节点 → 定位置 + 生命周期 → 主线开讲**。
//! 差别只在目标节点从哪来：`Start` 指定节点；`Next` 按阅读序取下一个（到末端即拒绝，
//! 不多做动作）。

use std::path::PathBuf;

use crate::chat::converge::{self, SectionRef};
use crate::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use crate::db::{is_section, next_section, StateDb};
use crate::run::{emit_phase, ActivitySink, DeltaSink, LlmSettings, PhaseSink, SectionPhase};

/// 目标节点从哪来。
pub enum SectionTarget {
    /// 开始学习指定节点（节点行 id）。
    Start(String),
    /// 按阅读序推进到下一节。
    Next,
}

/// 一次「开始学习 / 下一节」的输入。
pub struct SectionRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 会话目录（每领域一个 `session.jsonl`）。
    pub session_dir: PathBuf,
    /// 目标节点从哪来。
    pub target: SectionTarget,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 正文增量出口（桌面端转成 `chat://delta` 事件；`None` = 不转）。
    pub on_delta: Option<DeltaSink>,
    /// 过程活动出口（桌面端转成 `chat://activity` 事件；`None` = 不转）。
    /// 只覆盖**开讲轮**（收束的提炼过程有自己的进度条，不走这个口子）。
    pub on_activity: Option<ActivitySink>,
    /// 收束进度出口（桌面端转成 `chat://phase` 事件；`None` = 不转）。
    pub on_phase: Option<PhaseSink>,
}

/// 一次「开始学习 / 下一节」的结果（IPC 形状）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SectionTurn {
    /// 本节节点行 id。
    pub node_id: String,
    /// 本节节点名。
    pub label: String,
    /// 本次收束正文（本节没有可收束的内容时为 `None`）。
    pub converge: Option<String>,
    /// 本次折叠的支线数。
    pub folded: usize,
    /// 教学轮（主线）。
    pub chat: ChatTurn,
}

/// 跑一次「开始学习 / 下一节」。
pub async fn section_turn(req: SectionRequest) -> Result<SectionTurn, String> {
    let db = StateDb::open(&req.db_path).map_err(|e| format!("打开状态库失败: {e}"))?;
    let domain_id = db
        .resolve_domain_id(Some(&req.domain))?
        .ok_or_else(|| format!("状态库里没有领域「{}」", req.domain))?;

    // 1. 先定位目标节点：到末端（下一节没有落点）就什么都不动，不做收束
    let snap = db.snapshot(&domain_id)?;
    let (node_id, label, lifecycle) = match &req.target {
        SectionTarget::Start(node_id) => {
            let node = snap
                .nodes
                .iter()
                .find(|n| &n.id == node_id)
                .ok_or_else(|| format!("图上没有节点 {node_id}"))?;
            // 根是领域挂载点，不是一节：指到它就顺延到第一章（与「下一节」同一口径）
            let target = if is_section(node) {
                node
            } else {
                next_section(&snap.nodes, Some(&node.id))
                    .ok_or_else(|| "图上还没有可讲的章节".to_string())?
            };
            (
                target.id.clone(),
                target.label.clone(),
                target.lifecycle.clone(),
            )
        }
        SectionTarget::Next => {
            let next = db
                .next_node_after(&domain_id, snap.current_node_id.as_deref())?
                .ok_or_else(|| "已是最后一节，没有下一节了".to_string())?;
            (next.id, next.label, next.lifecycle)
        }
    };

    // 2. 收束（本节有互动才干活；记录挂在正在学的这一节上——先读好，收束不碰库）
    let section = SectionRef {
        node_id: snap.current_node_id.clone(),
        label: snap
            .current_node_id
            .as_ref()
            .and_then(|id| snap.nodes.iter().find(|n| &n.id == id))
            .map(|n| n.label.clone()),
    };
    let outcome = converge::converge(
        &req.session_dir,
        &req.domain,
        section,
        &req.llm,
        req.on_phase.as_ref(),
    )
    .await?;

    // 3. 定位置 + 生命周期推进（只升不降）
    db.set_current_node(&domain_id, &node_id)?;
    if lifecycle == "待补" {
        db.set_node_lifecycle(&node_id, "学习中")?;
    }

    // 4. 主线开讲（收束已完成，明说一句：前端的进度条从「收束」翻到「生成」）
    emit_phase(req.on_phase.as_ref(), SectionPhase::Generate);
    // 这一轮的那句不带节点名：节点名是图上的锚点键，不是这一节的内容——
    // 讲什么由 spec 段（本节教学材料）定。
    //
    // **开场要求写在任务消息里，不写在 system 段**：system 段的自查清单会被系统性无视，
    // 任务消息里的才稳定生效（同 AGENTS.md 的实测教训）。而且**放在最前**——
    // 说话顺序本身就是权重：先说的约束才管得住第一段（实测开场仍是「本节 = X，分五步」）。
    let message = match &req.target {
        SectionTarget::Start(_) => {
            "开始本节。第一段直接入题：用一件他马上能动手做的事、或一个具体场景开头；\
             不要交代本节要讲什么、分几步走（那是备课笔记，不是给他的正文）。\
             然后按「本节教学材料」的规格逐段把这一节讲完；不要写领域总览、路线图或分支串联。"
        }
        SectionTarget::Next => {
            "进入下一节。第一段直接入题（同上：不要交代本节要讲什么、分几步走）；\
             按新的「本节教学材料」接着讲；不要回顾上一节的全文。"
        }
    };
    let chat = chat_turn(ChatRequest {
        domain: req.domain.clone(),
        db_path: req.db_path.clone(),
        session_dir: req.session_dir.clone(),
        message: message.to_string(),
        branch: None,
        ask_term: None,
        llm: req.llm,
        on_delta: req.on_delta,
        on_activity: req.on_activity,
    })
    .await?;

    Ok(SectionTurn {
        node_id,
        label,
        converge: outcome.text,
        folded: outcome.folded.len(),
        chat,
    })
}
