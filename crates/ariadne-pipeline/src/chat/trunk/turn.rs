//! 主干陪伴 agent（线②）的一轮实现：读状态 → 压摘要 → 跑一轮 → 沉淀回库。
//!
//! 上下文机制按总体设计 5.9：**不靠原始聊天记录**，靠四张表快照压成 digest
//! （外加已折叠支线的摘要）。所以每轮都是自足的——连续性在库里，不在会话文件里。
//!
//! 会话落盘：每领域一个 `session.jsonl`，每轮「读出 → 续跑 → 写回」。
//! 支线要有多轮上下文，会话就必须跨轮活着（见 [`crate::chat::session`]）。

use std::path::PathBuf;
use std::sync::Arc;

use ariadne_agent::driver::{ResumeTurn, WriteNudge};
use ariadne_agent::tools::fs::Workspace;
use ariadne_agent::tools::web::Renderer;
use cos::agent::Agent;
use cos::system_prompt::PromptSection;
use cos::{run_turn, Session, TurnSummary, UserMessage};

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::chat::branch::folded_of;
use crate::chat::converge;
use crate::chat::learn;
use crate::chat::session::{load_session, session_id, session_path};
use crate::chat::state_digest::{state_digest, DEFAULT_BUDGET};
use crate::chat::term_ask;
use crate::db::StateDb;
use crate::prompts;
use crate::run::{attach_tool_activity, ActivitySink, DeltaSink, LlmSettings};

use super::sediment::{flush_pending, flush_terms, label_index, stamped, truncate};
use super::summary;

/// 一轮对话的输入。
pub struct ChatRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 会话目录（每领域一个 `session.jsonl`）。
    pub session_dir: PathBuf,
    /// 用户这一轮说的话（术语追问时留空，见 [`ChatRequest::ask_term`]）。
    pub message: String,
    /// 在哪条支线里说（`None` = 主干）。
    pub branch: Option<String>,
    /// 术语追问：给出术语名即为一轮自动提问。
    ///
    /// 可见的问题由 [`term_ask::question`] 组装（`message` 此时不用），
    /// 「落一张卡」的本轮要求由 [`term_ask::requirement`] 追加在状态摘要末尾。
    pub ask_term: Option<String>,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 正文增量出口（桌面端转成 `chat://delta` 事件；`None` = 不转，CLI 就是这条）。
    pub on_delta: Option<DeltaSink>,
    /// 过程活动出口（桌面端转成 `chat://activity`：思考增量 + 工具往返；
    /// `None` = 不转，CLI 就是这条）。只在生成期上屏，轮末由投影接手。
    pub on_activity: Option<ActivitySink>,
    /// 本地配置路径（加载 `[search]` / `[browser]` / `[shell]` 设置；`None` = 缺省查找）。
    pub config_path: Option<String>,
    /// 命令审批接线（桌面端弹窗 / CLI 自动决议；`None` = 不挂 `run_command`）。
    pub approval: Option<crate::run::approval::ApprovalContext>,
    /// 同轮续跑：失败恢复时接着这一轮跑（不新开 turn）。
    ///
    /// 调用方（`chat::section` 的重试）负责先摘掉会话尾部 `turn/end`；本层只把
    /// 轮号交给驱动器。
    pub resume_turn: Option<u32>,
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

/// 同轮续跑：等驱动器收尾后，总结**这一轮**。
///
/// cos 的 `run_turn` 按「会话最后一轮 + 1」总结——续跑没有新开 turn，用它会
/// 总结到一个不存在的轮号上（reply 空、错误丢失）。
async fn run_resumed_turn(agent: &Arc<dyn Agent>, message: String, turn: u32) -> TurnSummary {
    agent.followup(UserMessage::new(message));
    agent.when_idle().await;
    summary::summarize(agent.session(), turn)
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

    // 术语追问：可见的问题在这里定（句子的家在 `chat::term_ask`），「落一张卡」的要求
    // 追加在摘要末尾——与上一段是同一条实测教训（清单贴任务消息才生效）。
    let message = match req.ask_term.as_deref() {
        Some(term) => {
            digest.push_str(&term_ask::requirement(term));
            term_ask::question(term)
        }
        None => req.message.clone(),
    };

    // 3. 装配：工具面 + 提示词段（core + 主干角色 + 本轮状态摘要
    //    [+ 教学模式 + 规格 + 干级收束]）交给统一装配层
    std::fs::create_dir_all(&req.session_dir).map_err(|e| format!("创建会话目录失败: {e}"))?;
    let path = session_path(&req.session_dir);

    // 课程目录 / 材料根：有课程目录时 fs 根是课程目录（源码与材料同根）；
    // 没有时是研究资料工作区（旧课程也能读 references/）。
    let base = req
        .session_dir
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let course_dir = db.domain_course_dir(&domain_id).ok().flatten();
    let course_paths = crate::run::resolve_course_paths(
        base,
        &req.domain,
        course_dir.as_deref().map(std::path::Path::new),
    );
    let workspace = (course_dir.is_some() || course_paths.research.exists())
        .then(|| Workspace::new_free(course_paths.fs_root.clone()));
    // 联网 / 浏览器设置：配了才挂；解析失败不静默降级。
    let search = crate::run::load_search(req.config_path.as_deref())
        .map_err(|e| format!("加载检索设置失败: {e}"))?;
    let renderer = crate::run::load_browser(req.config_path.as_deref())
        .map_err(|e| format!("加载浏览器设置失败: {e}"))?
        .map(|config| Renderer::new(&config))
        .transpose()
        .map_err(|e| format!("初始化浏览器渲染器失败: {e}"))?;

    let mut sections = vec![
        prompts::section(prompts::CORE, prompts::ORDER_CORE),
        prompts::section(prompts::TRUNK, prompts::ORDER_ROLE),
        PromptSection::new("state", prompts::ORDER_RUNTIME, digest.clone()),
    ];
    if let Some(anchor) = &learn_anchor {
        sections.push(prompts::section(prompts::LEARN, prompts::ORDER_LEARN));
        // 规格每轮重注入：规格可能被编辑，成本仅 KB 级——随库刷新与 state 段同一模式。
        // 库错直接冒出来，不再 `.ok()` 静默退化成「没有规格」。
        let spec_row = db
            .list_chapter_specs(&domain_id)?
            .into_iter()
            .find(|s| s.node_id == anchor.node_id);
        // 本节材料：locator + 正文路径（线② 读文件 / 线③ 对着材料判都用同一份）。
        let materials_rows = db.materials_of_node(&anchor.node_id).unwrap_or_default();
        sections.push(PromptSection::new(
            "spec",
            prompts::ORDER_RUNTIME_SPEC,
            learn::spec_section(
                anchor,
                &snap,
                spec_row.as_ref(),
                &materials_rows,
                &course_paths,
            ),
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
        // 设计 5.8 的授权切面：下钻 + 落卡 + 待补 + 术语；
        // 课程目录模式下再加文件 / 联网 / 命令（危险命令先审批）。
        tools: AgentTools::companion(
            Some(Arc::new(snap.clone())),
            workspace,
            search,
            renderer,
            req.approval.clone(),
        ),
        model: req.llm.model.clone(),
        max_tokens: 16384,
        // 主线教学轮才挂落笔提醒：查资料查到第 6/12 步还没正文就催一次。
        // 支线提问与研究线不挂——它们的工具步是正常干活，不该被催着写正文。
        write_nudge: learn_anchor.as_ref().map(|_| WriteNudge {
            after_tool_steps: learn::WRITE_NUDGE_AFTER_TOOL_STEPS,
            first: learn::WRITE_NUDGE_FIRST,
            second: learn::WRITE_NUDGE_SECOND,
        }),
        // 有出口就包一层：正文 / 推理逐段转给宿主（线② 的逐字上屏与等待期活动），
        // 分片照旧给驱动器
        adapter: req.llm.build_streaming_adapter(
            &session_id(&req.domain),
            req.on_delta.clone(),
            req.on_activity.clone(),
        ),
    };
    let (assembled, tooling) = assemble_agent(setup).await?;
    // 工具活动出口：在装配根上挂「开始 / 结束」监听（等待期上屏）。
    // face 要拿住到一轮跑完——drop 即卸载，所以它是本条语句块的局部变量。
    let _activity_face = match req.on_activity.clone() {
        Some(sink) => Some(attach_tool_activity(&assembled.app.root, sink)?),
        None => None,
    };
    let agent = assembled.agent.clone();
    // 同轮续跑：把轮号交给驱动器（服务在装配 root 上，工厂建 agent 时已接好）。
    if let Some(turn) = req.resume_turn {
        let resume = assembled
            .app
            .root
            .get::<ResumeTurn>()
            .map_err(|error| format!("续跑服务缺失：{error}"))?;
        resume.request(turn);
    }
    let cards = tooling.cards.clone();
    let pending = tooling.pending.clone();
    let terms = tooling.terms.clone();

    // 4. 跑一轮（同轮续跑时轮号没变，不能再用 cos 的 `run_turn` 总结）
    let summary = match req.resume_turn {
        Some(turn) => run_resumed_turn(&agent, message.clone(), turn).await,
        None => run_turn(&agent, UserMessage::new(message.clone()), None).await,
    };
    let reply = summary.reply.clone();

    // 5. 沉淀回库（工具只收集，落库在这一步）——支线里的沉淀同样回流到同一个库，
    //    并盖上「落在哪条支线」的章（术语追问靠它回会话取完整回答）
    let label_ids = label_index(&snap);
    let mut batch = stamped(&cards.list(), req.branch.as_deref());
    if let Some(term) = req.ask_term.as_deref() {
        // 术语追问的不变量在落库前钉住：卡名必须恰为术语原文（term_ask::pin_concept）
        term_ask::pin_concept(&mut batch, term);
    }
    let flush = db
        .flush_cards(&domain_id, &batch, &label_ids)
        .map_err(|e| format!("落卡失败: {e}"))?;
    let mut card_count = flush.inserted;
    let mut pending_count = flush_pending(&db, &domain_id, &pending.list(), &label_ids)?;
    let mut term_count = flush_terms(&db, &domain_id, &terms.list())?;

    // 5b. 库级拒收自动纠正（上限 1 轮）：把「哪几条没落上、为什么」喂回去让模型改。
    //     术语追问多一条触发：整轮没为该术语落上恰名卡也喂一轮（br_5 实测：讲完
    //     但 write_card 一次没调）。驱动支持一轮接一轮，这里就是再跑一次 run_turn；
    //     新一轮的沉淀同样轮末落库。
    //
    //     **同轮续跑时不做「重复落卡」纠正**：那些重复多半是上一轮（同一节）已经
    //     落过的卡，再跑一轮只会在画布上多长一张卡，破坏原地重试。
    let mut reply = reply;
    let mut corrections = 0usize;
    let fix = if !flush.skipped.is_empty() && req.resume_turn.is_none() {
        Some(format!(
            "【修正】以下沉淀未落库（库内已有同概念活跃卡）：{}。请改用更新既有概念的路径，\
             或换一个准确的概念名后重新调用 write_card；若确实无法落，请在回复里说明。",
            flush.skipped.join("、")
        ))
    } else if let Some(term) = req.ask_term.as_deref() {
        term_ask::correction_if_unsettled(&db, &domain_id, term)?
    } else {
        None
    };
    if let Some(fix) = fix {
        let (cards_before, pending_before, terms_before) =
            (cards.list().len(), pending.list().len(), terms.list().len());
        let second = run_turn(&agent, UserMessage::new(fix), None).await;
        corrections = 1;
        let cards_now = cards.list();
        let mut second_batch = stamped(&cards_now[cards_before..], req.branch.as_deref());
        if let Some(term) = req.ask_term.as_deref() {
            term_ask::pin_concept(&mut second_batch, term);
        }
        let again = db
            .flush_cards(&domain_id, &second_batch, &label_ids)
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
        // 术语追问的「问过什么」记的是组装出来的那句，不是空的 message
        Some(branch) => format!("[支线 {branch}] {message}"),
        None => message.clone(),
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
