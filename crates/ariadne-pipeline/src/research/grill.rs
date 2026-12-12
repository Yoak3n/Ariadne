//! 线① 的澄清对话（grill）：多轮聊天，收敛 brief + 框架草稿。
//!
//! 独立步骤，不占六阶段表：用户带着需求进来，agent 用 `ask_user` 提问卡问清目标/范围/
//! 起点/深浅，最后提交 `submit_learning_brief`（与可选的 `submit_framework_draft`）。
//! 会话跨轮存活（`sessions/<slug>/grill.jsonl`），brief/草稿另有 JSON + Markdown 落盘，
//! 供工作台重启后恢复。

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ariadne_agent::domain::{
    AskSink, AskUserTool, BriefStore, CourseTitleStore, FrameworkDraft, FrameworkDraftStore,
    LearningBrief, SubmitCourseTitleTool, SubmitFrameworkDraftTool, SubmitLearningBriefTool,
};
use cos::session::{load_jsonl, Session};
use cos::{run_turn, UserMessage};
use serde::Serialize;

use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::run::{emit_note, sessions_dir, slugify_domain, LlmSettings};

/// 一次澄清轮的全部输入。
pub struct GrillParams {
    /// 用户学习需求原文（会话目录 / 会话 id 的稳定键）。
    pub domain: String,
    /// 用户这一轮说的话（首轮可以是「开始澄清」）。
    pub message: String,
    /// 已有 brief 的 Markdown（可空；用于让 agent 不重复问）。
    pub brief: Option<String>,
    /// 当前框架大纲文本（可空；用于让 agent 保留用户结构）。
    pub framework: Option<String>,
    /// 应用数据目录（`sessions/<slug>` 的父目录）。
    pub work_dir: PathBuf,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 取消标志。
    pub cancel: Option<Arc<AtomicBool>>,
    /// 提问通道（UI 画成提问卡）。
    pub ask: Arc<dyn AskSink>,
}

/// 一轮澄清的结果。
#[derive(Debug, Clone, Serialize)]
pub struct GrillReply {
    /// assistant 正文。
    pub reply: String,
    /// 本轮新提交的 brief。
    pub brief: Option<LearningBrief>,
    /// 本轮新提交的框架草稿。
    pub draft: Option<FrameworkDraft>,
    /// 本轮新提交的课程名。
    pub title: Option<String>,
    /// 工具层拒收记录。
    pub rejected: Vec<String>,
}

/// 跑一轮澄清；多轮由 UI 每轮调用一次。
pub async fn grill_turn(params: GrillParams) -> Result<GrillReply, String> {
    let slug = slugify_domain(&params.domain);
    let dir = sessions_dir(&params.work_dir, &slug);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("创建澄清会话目录失败（{}）: {e}", dir.display()))?;
    let session_path = dir.join("grill.jsonl");
    let session = load_session(&session_path, &slug)?;

    let brief_store = Arc::new(BriefStore::new());
    let draft_store = Arc::new(FrameworkDraftStore::new());
    let title_store = Arc::new(CourseTitleStore::new());
    let tools = AgentTools::none()
        .with(Arc::new(SubmitLearningBriefTool::new(brief_store.clone())))
        .with(Arc::new(SubmitFrameworkDraftTool::new(draft_store.clone())))
        .with(Arc::new(SubmitCourseTitleTool::new(title_store.clone())))
        .with(Arc::new(AskUserTool::new(params.ask.clone())));
    let setup = AgentSetup {
        session_id: format!("grill-{slug}"),
        session_path: Some(session_path.display().to_string()),
        session,
        role: "grill".into(),
        sections: crate::prompts::grill_sections(),
        tools,
        model: params.llm.model.clone(),
        max_tokens: 16384,
        adapter: params.llm.build_resilient_adapter(&format!("grill-{slug}")),
    };
    let (assembled, _tooling) = assemble_agent(setup).await.map_err(|e| e.to_string())?;

    let previous = std::fs::read_to_string(dir.join("grill.md")).ok();
    append_section(&dir, "用户", &params.message)?;
    let task = grill_task(&params, previous.as_deref());
    let mut summary = run_turn(
        &assembled.agent,
        UserMessage::new(task.clone()),
        params.cancel.as_ref(),
    )
    .await;
    if let Some(error) = summary.error.clone() {
        emit_note("grill", format!("澄清轮次失败（重试一次）: {error}"));
        summary = run_turn(
            &assembled.agent,
            UserMessage::new(format!(
                "{task}\n\n（上一轮模型调用失败：{error}；请继续。）"
            )),
            params.cancel.as_ref(),
        )
        .await;
    }
    if let Some(error) = &summary.error {
        emit_note("grill", format!("澄清轮次失败: {error}"));
    }

    let brief = brief_store.take();
    let draft = draft_store.take();
    let title = title_store.take();
    let mut rejected = brief_store.take_rejections();
    rejected.extend(draft_store.take_rejections());

    if let Some(brief) = &brief {
        write_brief(&dir, brief)?;
        emit_note("grill", format!("已提交学习需求 brief：{}", brief.goal));
    }
    append_section(&dir, "助手", &summary.reply)?;
    if let Some(draft) = &draft {
        write_draft(&dir, draft)?;
        emit_note(
            "grill",
            format!(
                "已提交框架草稿：{} 个节点 / {} 个一级分支 / {} 层",
                draft.node_count(),
                draft.branch_count(),
                draft.depth()
            ),
        );
    }
    assembled.finish().await?;

    Ok(GrillReply {
        reply: summary.reply,
        brief,
        draft,
        title,
        rejected,
    })
}

fn grill_task(params: &GrillParams, previous: Option<&str>) -> String {
    let mut text = format!(
        "用户这一轮说：{}\n\n执行【课程澄清】轮：先看已有信息，判断还缺什么。\
         缺关键信息就用 `ask_user` 发一张小表单（1–3 题；能给选项的每题 2–4 个短选项）；\
         信息够了就调用 `submit_learning_brief` 提交 brief；\
         如果用户还没给框架，同时用 `submit_framework_draft` 提交一版草稿；\
         用户给了框架就保留结构、只补缺口。提交后用一两句话收尾。",
        params.message.trim()
    );
    if let Some(brief) = params
        .brief
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        text.push_str("\n\n## 已有 brief（不要重复问已覆盖的内容）\n");
        text.push_str(brief);
    }
    if let Some(framework) = params
        .framework
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        text.push_str("\n\n## 当前框架（用户已有结构，尽量保留）\n");
        text.push_str(framework);
    }
    if let Some(previous) = previous {
        let tail = transcript_tail(previous, 6000);
        if !tail.trim().is_empty() {
            text.push_str("\n\n## 之前的澄清记录（问答；不要重复已问过的）\n");
            text.push_str(&tail);
        }
    }
    text
}

/// 取 transcript 的尾部（约 `limit` 字），避免长会话吃光任务消息。
fn transcript_tail(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_string();
    }
    text.chars().skip(count - limit).collect()
}

fn load_session(path: &Path, slug: &str) -> Result<Option<Session>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let (header, events) =
        load_jsonl(path).map_err(|e| format!("澄清会话读不动（{}）: {e}", path.display()))?;
    Ok(Some(Session::from_events_at(
        format!("grill-{slug}"),
        events,
        header.created_at_ms,
    )))
}

/// 追加一段 `## 用户` / `## 助手`；提问卡的问答也走这里，重启后可回看。
fn append_section(dir: &Path, role: &str, text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() || (role == "用户" && text == "开始澄清") {
        return Ok(());
    }
    let path = dir.join("grill.md");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("打开 grill.md 失败（{}）: {e}", path.display()))?;
    use std::io::Write;
    writeln!(file, "\n## {role}\n{text}").map_err(|e| format!("写 grill.md 失败: {e}"))
}

fn write_brief(dir: &Path, brief: &LearningBrief) -> Result<(), String> {
    let json = serde_json::to_string_pretty(brief).map_err(|e| format!("brief 序列化失败: {e}"))?;
    std::fs::write(dir.join("brief.json"), json).map_err(|e| format!("写 brief.json 失败: {e}"))?;
    std::fs::write(dir.join("brief.md"), brief.to_markdown())
        .map_err(|e| format!("写 brief.md 失败: {e}"))
}

fn write_draft(dir: &Path, draft: &FrameworkDraft) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(draft).map_err(|e| format!("框架草稿序列化失败: {e}"))?;
    std::fs::write(dir.join("draft.json"), json).map_err(|e| format!("写 draft.json 失败: {e}"))?;
    std::fs::write(dir.join("draft.md"), draft.to_outline_text())
        .map_err(|e| format!("写 draft.md 失败: {e}"))
}
