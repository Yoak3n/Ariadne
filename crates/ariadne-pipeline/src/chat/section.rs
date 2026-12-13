//! 主线学习的三条命令：开始某一节 / 推进下一节 / 重试本节。
//!
//! 前两条同一条流水线：**收束（若本节有互动）→ 定位节点 → 定位置 + 生命周期 → 主线开讲**。
//! 差别只在目标节点从哪来：`Start` 指定节点；`StartHere` 取当前位置（空会话入口）；
//! `Next` 按课表取下一节（到末端即拒绝，不多做动作）。
//!
//! 课表按**节**开（[`crate::db::syllabus`]）：章有子节时只做分组，条目并进所属节；
//! 顺序是树前序（章 → 它的节 → 下一章）。
//!
//! `Retry` 是失败恢复：**原地续跑**失败的那一轮（同一个 turn → 同一张卡；摘掉会话
//! 尾部 `turn/end` 让驱动器接着跑），不重收束、不推进节点、不动生命周期
//! （那些副作用上一轮已经做过了）。失败轮之后不允许开分支（`branch::open_branch`
//! 的门槛），所以失败轮总是可续；旧日志留下的不可续情况直接报错，不另起一张卡。

use std::path::PathBuf;

use crate::chat::converge::{self, ConvergeOutcome, SectionRef};
use crate::chat::session::{last_trunk_turn_failed, load_session, prepare_resume};
use crate::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use crate::db::{is_lesson_node, lesson_at_or_after, StateDb};
use crate::run::{emit_phase, ActivitySink, DeltaSink, LlmSettings, PhaseSink, SectionPhase};

/// 目标节点从哪来。
pub enum SectionTarget {
    /// 开始学习指定节点（节点行 id）。
    Start(String),
    /// 从当前位置开讲（空会话的入口）：位置是一节就讲它，否则退回阅读序第一节。
    ///
    /// 与 [`Self::Next`] 的区别是「不往后挪」：生成图谱时 `path_state` 已经落在
    /// 建议起点的第一章，但那只是位置、不是「讲过」——空会话走 Next 会跳过它。
    StartHere,
    /// 按阅读序推进到下一节。
    Next,
    /// 重跑当前这一节的开讲轮（失败恢复）。
    Retry,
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
    /// 正文增量出口（桌面端据此逐字上屏；`None` = 不转）。
    pub on_delta: Option<DeltaSink>,
    /// 过程活动出口（桌面端等待期据此上屏；`None` = 不转）。
    /// 只覆盖**开讲轮**（收束的提炼过程有自己的进度条，不走这个口子）。
    pub on_activity: Option<ActivitySink>,
    /// 收束进度出口（桌面端据此显示收束到第几层；`None` = 不转）。
    pub on_phase: Option<PhaseSink>,
    /// 本地配置路径（加载 `[search]` / `[browser]` 设置；`None` = 缺省查找）。
    pub config_path: Option<String>,
    /// 命令审批接线（桌面端弹窗 / CLI 自动决议；`None` = 不挂 `run_command`）。
    pub approval: Option<crate::run::approval::ApprovalContext>,
    /// 取消通道：界面点「停止」时置 `true`，开讲轮调 `Agent::cancel` 收束。
    pub cancel: Option<tokio::sync::watch::Receiver<bool>>,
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

/// 重试时的任务消息：复用上一轮已经查到的上下文，把没讲完的补上。
///
/// 不重发「开始本节」——那会让模型重新查资料；也不提节点名（讲什么由 spec 段定）。
const RETRY_MESSAGE: &str =
    "继续本节。上一轮没有把这一节讲完。直接按「本节教学材料」把剩下的讲完：不要重新查资料，\
     前面查到的内容已经在上下文里；也不要重复已经讲过的段落。";

/// 没有分章规格就不开讲：错误里写清去哪儿补（研究面板的断点续跑）。
fn ensure_spec(has_spec: bool, label: &str) -> Result<(), String> {
    if has_spec {
        return Ok(());
    }
    Err(format!(
        "本节「{label}」还没有分章规格：先到「生成课程」面板勾「断点续跑」补跑分章规格，再开始学习。"
    ))
}

/// 跑一次「开始学习 / 下一节」。
pub async fn section_turn(req: SectionRequest) -> Result<SectionTurn, String> {
    let db = StateDb::open(&req.db_path).map_err(|e| format!("打开状态库失败: {e}"))?;
    let domain_id = db
        .resolve_domain_id(Some(&req.domain))?
        .ok_or_else(|| format!("状态库里没有领域「{}」", req.domain))?;

    // 1. 先定位目标节点：到末端（下一节没有落点）就什么都不动，不做收束
    let snap = db.snapshot(&domain_id)?;
    let (node_id, label, lifecycle, resume_turn) = match &req.target {
        SectionTarget::Start(node_id) => {
            let node = snap
                .nodes
                .iter()
                .find(|n| &n.id == node_id)
                .ok_or_else(|| format!("图上没有节点 {node_id}"))?;
            // 条目退回所属节；根 / 有子节的章顺延到它的第一节（与「下一节」同一口径）
            let target = lesson_at_or_after(&snap.nodes, Some(&node.id))
                .ok_or_else(|| "图上还没有可讲的章节".to_string())?;
            (
                target.id.clone(),
                target.label.clone(),
                target.lifecycle.clone(),
                None,
            )
        }
        SectionTarget::StartHere => {
            let target = lesson_at_or_after(&snap.nodes, snap.current_node_id.as_deref())
                .ok_or_else(|| "图上还没有可讲的章节".to_string())?;
            (
                target.id.clone(),
                target.label.clone(),
                target.lifecycle.clone(),
                None,
            )
        }
        SectionTarget::Next => {
            let next = db
                .next_node_after(&domain_id, snap.current_node_id.as_deref())?
                .ok_or_else(|| "已是最后一节，没有下一节了".to_string())?;
            (next.id, next.label, next.lifecycle, None)
        }
        SectionTarget::Retry => {
            let node = snap
                .current_node_id
                .as_ref()
                .and_then(|id| snap.nodes.iter().find(|n| &n.id == id))
                .ok_or_else(|| "当前没有正在学的章节，无法重试".to_string())?;
            if !is_lesson_node(&snap.nodes, node) {
                return Err("当前位置不是一节，无法重试".to_string());
            }
            let session = load_session(&req.session_dir, &req.domain)?;
            if !last_trunk_turn_failed(&session) {
                return Err("最近一次开讲已经完成，不需要重试".to_string());
            }
            // 在 prepare_resume 改写会话之前先过规格门槛：否则重试被拒后，
            // 磁盘上的会话已经少了一条 turn/end，后面的轮次会看到「未收尾的旧轮」。
            ensure_spec(db.has_chapter_spec(&domain_id, &node.id)?, &node.label)?;
            // 无法原轮续跑只可能是旧日志留下的（失败轮之后曾有分支事件；新规则下
            // 失败轮禁止开分支）。报错而不是新开一轮——重试绝不往画布上加卡。
            let resume = prepare_resume(&session, &req.session_dir, &req.domain)?
                .ok_or_else(|| "这一轮后面已经开过支线，无法原地重试".to_string())?;
            (
                node.id.clone(),
                node.label.clone(),
                node.lifecycle.clone(),
                Some(resume),
            )
        }
    };

    // 没有分章规格就不开讲：规格是写作阶段的唯一输入，缺了只会讲成即兴综述。
    // 门槛放在收束 / 定位置 / 生命周期之前，不产生副作用也不花模型钱。
    ensure_spec(db.has_chapter_spec(&domain_id, &node_id)?, &label)?;

    // 2. 收束（本节有互动才干活；记录挂在正在学的这一节上——先读好，收束不碰库）
    //    重试不重收束：上一轮已经收过，再收一次只会把同一批互动再提炼一遍。
    let outcome = if matches!(&req.target, SectionTarget::Retry) {
        ConvergeOutcome {
            text: None,
            folded: Vec::new(),
        }
    } else {
        let section = SectionRef {
            domain_id: domain_id.clone(),
            node_id: snap.current_node_id.clone(),
            label: snap
                .current_node_id
                .as_ref()
                .and_then(|id| snap.nodes.iter().find(|n| &n.id == id))
                .map(|n| n.label.clone()),
        };
        converge::converge(
            &req.session_dir,
            &req.domain,
            section,
            &req.db_path,
            &req.llm,
            req.on_phase.as_ref(),
        )
        .await?
    };

    // 3. 定位置 + 生命周期推进（只升不降）；重试时位置已经在这一节上。
    if !matches!(&req.target, SectionTarget::Retry) {
        db.set_current_node(&domain_id, &node_id)?;
        if lifecycle == "待补" {
            db.set_node_lifecycle(&node_id, "学习中")?;
        }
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
        SectionTarget::Start(_) | SectionTarget::StartHere => {
            "开始本节。第一段直接入题：用一件他马上能动手做的事、或一个具体场景开头；\
             不要交代本节要讲什么、分几步走（那是备课笔记，不是给他的正文）。\
             然后按「本节教学材料」的规格把整节讲完；不要写领域总览或分支串联，\
             本节内部的条目关系按规格讲。\
             排版：用 Markdown 标题分节（## / ###），每段 2–4 句，代码块独立成段；\
             不要用整段加粗当标题。"
        }
        SectionTarget::Next => {
            "进入下一节。第一段直接入题（同上：不要交代本节要讲什么、分几步走）；\
             按新的「本节教学材料」把整节讲完；不要回顾上一节的全文。\
             排版：用 Markdown 标题分节（## / ###），每段 2–4 句，代码块独立成段；\
             不要用整段加粗当标题。"
        }
        SectionTarget::Retry => RETRY_MESSAGE,
    };
    let chat = chat_turn(ChatRequest {
        domain: req.domain.clone(),
        db_path: req.db_path.clone(),
        session_dir: req.session_dir.clone(),
        message: message.to_string(),
        references: Vec::new(),
        branch: None,
        ask_term: None,
        llm: req.llm,
        on_delta: req.on_delta,
        on_activity: req.on_activity,
        config_path: req.config_path.clone(),
        approval: req.approval.clone(),
        resume_turn,
        cancel: req.cancel.clone(),
    })
    .await?;

    // 课表台账：轮号 → 教学节点（画布按章画分隔线用）。写失败不拖垮这一轮——
    // 分隔线是显示件，丢了只少一条线。
    if let Some(turn) = chat.turn {
        let _ = crate::chat::section_log::record(&req.session_dir, turn, &node_id);
    }

    Ok(SectionTurn {
        node_id,
        label,
        converge: outcome.text,
        folded: outcome.folded.len(),
        chat,
    })
}

#[cfg(test)]
mod tests {
    use super::ensure_spec;

    #[test]
    fn no_spec_blocks_the_section_with_a_pointer_to_resume() {
        let error = ensure_spec(false, "RISC-V 预备").unwrap_err();
        assert!(error.contains("还没有分章规格"), "{error}");
        assert!(error.contains("断点续跑"), "要告诉用户去哪儿补：{error}");
        assert!(ensure_spec(true, "RISC-V 预备").is_ok());
    }
}
