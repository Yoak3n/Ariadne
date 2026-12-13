//! 收束的编排侧：收集本节互动 → 逐级提炼（收束点选择见 [`super::plan`]）→ 折叠 →
//! 把干级收束写进会话。
//!
//! 会话里那条收束记录是**模型视野的地板**（见 `ariadne_agent::driver::context`）：
//! 它之前的原文不再喂给模型，收束正文由运行时段注入——主线接下来的内容接的就是
//! 这份提炼。

use std::collections::HashMap;
use std::path::Path;

use cos::session::{Session, SessionEvent, SessionEventData};
use cos::{run_turn, UserMessage};

use ariadne_agent::driver::{converge_floor, CONVERGE_EVENT};

use super::plan::{
    branch_facts, converge_points, live_branches, relevant_branches, relevant_children_of,
};
use super::user_inputs::user_input_lines;
use crate::assemble::{assemble_agent, AgentSetup, AgentTools};
use crate::chat::session::{load_session, save_session};
use crate::prompts;
use crate::run::{emit_phase, LlmSettings, PhaseSink, SectionPhase};

/// 单次提炼输入的字符上限（超了留头尾、中间省略）。
const INPUT_CAP: usize = 16_000;
/// 助手回复在收束输入里的截断（用户原话全量保留）。
const REPLY_EXCERPT: usize = 200;
/// 提炼输出的 token 预算。
const DISTILL_MAX_TOKENS: u32 = 8192;

/// 收束结果。
pub struct ConvergeOutcome {
    /// 干级收束正文（`None` = 本节没有可收束的内容，未空转）。
    pub text: Option<String>,
    /// 已折叠的支线 id（从叶到支的顺序）。
    pub folded: Vec<String>,
}

/// 收束记录挂的节（调用方在收束前读好）。
pub struct SectionRef {
    /// 课程行 id（读用户笔记 / 作答历史用）。
    pub domain_id: String,
    /// 节点行 id（指不到就是 `None`）。
    pub node_id: Option<String>,
    /// 节点名。
    pub label: Option<String>,
}

/// 最近的收束正文（注入 `converge` 段用；无则 `None`）。
pub fn latest_text(session: &Session) -> Option<String> {
    let events = session.events();
    let floor = converge_floor(&events)?;
    events.iter().find(|e| e.seq == floor).and_then(marker_text)
}

/// 收束一节：从叶到支逐级提炼，最后把干级收束写进会话。
///
/// `phase` 给出时，每一级提炼开始前报一次进度（桌面端显示「摘要收到第几层」）。
pub async fn converge(
    dir: &Path,
    domain: &str,
    section: SectionRef,
    db_path: &Path,
    llm: &LlmSettings,
    phase: Option<&PhaseSink>,
) -> Result<ConvergeOutcome, String> {
    let session = load_session(dir, domain)?;
    let events = session.events();
    let floor = converge_floor(&events).unwrap_or(0);
    let previous = events.iter().find(|e| e.seq == floor).and_then(marker_text);

    // 本节每个位置的互动行（`None` = 主干）。
    let mut lines: HashMap<Option<String>, Vec<String>> = HashMap::new();
    let mut turn_branch: HashMap<u32, Option<String>> = HashMap::new();
    let mut assistant_by_turn: HashMap<u32, String> = HashMap::new();
    for event in events.iter().filter(|e| e.seq > floor) {
        if let Some(line) = render_event(event) {
            lines.entry(event.branch.clone()).or_default().push(line);
        }
        match &event.data {
            SessionEventData::TurnStart { turn } => {
                turn_branch
                    .entry(*turn)
                    .or_insert_with(|| event.branch.clone());
            }
            SessionEventData::AssistantMessage { turn, message, .. } => {
                turn_branch
                    .entry(*turn)
                    .or_insert_with(|| event.branch.clone());
                let text = message.text();
                if !text.is_empty() {
                    let slot = assistant_by_turn.entry(*turn).or_default();
                    if !slot.is_empty() {
                        slot.push_str("\n\n");
                    }
                    slot.push_str(&text);
                }
            }
            _ => {}
        }
    }
    // 用户自己的输入（笔记 / 选择题作答）也是收束源：附在对应支线的互动后面。
    let user_inputs = user_input_lines(&section, db_path, &turn_branch, &assistant_by_turn);
    for (branch, extra) in user_inputs {
        lines.entry(branch).or_default().extend(extra);
    }
    let active: std::collections::HashSet<String> = lines.keys().flatten().cloned().collect();
    if active.is_empty() && lines.get(&None).is_none_or(Vec::is_empty) {
        // 本节没有互动：不空转（也不写记录——没有新东西可以收）。
        return Ok(ConvergeOutcome {
            text: None,
            folded: Vec::new(),
        });
    }

    let facts = branch_facts(&events);
    let relevant = relevant_branches(&facts, &active);
    let live = live_branches(&session.branch_tree());
    let session_id = format!("converge-{domain}");

    // 叶 → 支：逐个收束点（深 → 浅）提炼 + 折叠其子支线。
    // 层号就按这个顺序数：第 1 层最深，最后一级是干——与前端进度条的走向一致。
    let points = converge_points(&facts, &relevant);
    let total = points.len() + 1;
    let mut folded: Vec<String> = Vec::new();
    let mut summaries: HashMap<String, String> = HashMap::new();
    for (index, point) in points.iter().enumerate() {
        emit_phase(
            phase,
            SectionPhase::Converge {
                level: index + 1,
                total,
                label: facts.label(point),
                trunk: false,
            },
        );
        let own = lines.get(&Some(point.clone())).cloned().unwrap_or_default();
        let children = relevant_children_of(&facts, &relevant, Some(point.as_str()));
        let mut input = format!(
            "【收束点·支线】{}\n\n## 本处互动\n{}\n",
            facts.label(point),
            block(&own)
        );
        for child in &children {
            input.push_str(&format!(
                "\n## 子支线：{}\n{}\n",
                facts.label(child),
                child_content(&lines, &summaries, child)
            ));
        }
        let reply = distill(llm, &session_id, cap_input(input)).await?;
        let (body, by_label) = parse_distill(&reply);
        if body.is_empty() {
            return Err(format!("收束点「{}」提炼为空正文", facts.label(point)));
        }
        for child in &children {
            fold_branch(
                &session,
                child,
                &fold_summary(&facts, &summaries, &by_label, child),
                &live,
                &mut folded,
            )?;
        }
        summaries.insert(point.clone(), body);
    }

    // 支 → 干：最后一级（主干）。
    emit_phase(
        phase,
        SectionPhase::Converge {
            level: total,
            total,
            label: "主干".to_string(),
            trunk: true,
        },
    );
    let own = lines.get(&None).cloned().unwrap_or_default();
    let top = relevant_children_of(&facts, &relevant, None);
    let mut input = String::from("【收束点·主干（最终级）】\n");
    if let Some(previous) = &previous {
        input.push_str(&format!(
            "\n## 上一次收束（累积；不要丢里面的信息）\n{previous}\n"
        ));
    }
    input.push_str(&format!("\n## 主线互动\n{}\n", block(&own)));
    for child in &top {
        input.push_str(&format!(
            "\n## 支线：{}\n{}\n",
            facts.label(child),
            child_content(&lines, &summaries, child)
        ));
    }
    let reply = distill(llm, &session_id, cap_input(input)).await?;
    let (body, by_label) = parse_distill(&reply);
    for child in &top {
        fold_branch(
            &session,
            child,
            &fold_summary(&facts, &summaries, &by_label, child),
            &live,
            &mut folded,
        )?;
    }
    if body.is_empty() {
        return Err("干级收束提炼为空正文".into());
    }

    // 收束记录（主干上、两轮之间）：模型视野的新地板。
    session
        .enter_branch(None)
        .map_err(|e| format!("回主干失败: {e}"))?;
    session.append(SessionEventData::Custom {
        name: CONVERGE_EVENT.into(),
        data: serde_json::json!({
            "node_id": section.node_id,
            "label": section.label,
            "text": body,
        }),
    });
    save_session(&session, dir, domain)?;

    Ok(ConvergeOutcome {
        text: Some(body),
        folded,
    })
}

/// 折叠一条支线（摘要为收束产出）；已折叠且此后没动过的不重复折。
fn fold_branch(
    session: &Session,
    branch: &str,
    summary: &str,
    live: &HashMap<String, bool>,
    folded: &mut Vec<String>,
) -> Result<(), String> {
    if live.get(branch).copied() != Some(true) {
        return Ok(());
    }
    session
        .enter_branch(Some(branch))
        .map_err(|e| format!("进支线失败: {e}"))?;
    session
        .close_branch(summary)
        .map_err(|e| format!("折叠支线失败: {e}"))?;
    folded.push(branch.to_string());
    Ok(())
}

/// 子支线在上一级提炼输入里的内容：已收束用其小结，否则给原始互动。
fn child_content(
    lines: &HashMap<Option<String>, Vec<String>>,
    summaries: &HashMap<String, String>,
    child: &str,
) -> String {
    match summaries.get(child) {
        Some(summary) => format!("（已收束于本级之下：{summary}）"),
        None => block(
            lines
                .get(&Some(child.to_string()))
                .map_or(&[][..], Vec::as_slice),
        ),
    }
}

/// 子支线的折叠摘要：已收束的用它自己的小结，叶用提炼输出里对应的行，缺则兜底。
fn fold_summary(
    facts: &super::plan::BranchFacts,
    summaries: &HashMap<String, String>,
    by_label: &HashMap<String, String>,
    child: &str,
) -> String {
    summaries
        .get(child)
        .cloned()
        .or_else(|| by_label.get(&facts.label(child)).cloned())
        .unwrap_or_else(|| "（收束时未产出摘要）".to_string())
}

/// 一次提炼调用（无工具、不落会话——同线③ 检查的装配方式）。
async fn distill(llm: &LlmSettings, session_id: &str, input: String) -> Result<String, String> {
    let setup = AgentSetup {
        session_id: session_id.to_string(),
        session_path: None,
        session: None,
        role: "converge".into(),
        // 段序显式：纪律 10 / 收束角色 20
        sections: vec![
            prompts::section(prompts::CORE, prompts::ORDER_CORE),
            prompts::section(prompts::CONVERGE, prompts::ORDER_ROLE),
        ],
        tools: AgentTools::none(),
        model: llm.model.clone(),
        max_tokens: DISTILL_MAX_TOKENS,
        adapter: llm.build_resilient_adapter(session_id),
    };
    let (assembled, _tooling) = assemble_agent(setup).await?;
    let summary = run_turn(&assembled.agent, UserMessage::new(input), None).await;
    assembled.finish().await?;
    if let Some(error) = summary.error.clone() {
        return Err(format!("收束提炼失败: {error}"));
    }
    let reply = summary.reply.trim().to_string();
    if reply.is_empty() {
        return Err("收束提炼返回空正文".into());
    }
    Ok(reply)
}

/// 从收束记录事件取正文。
fn marker_text(event: &SessionEvent) -> Option<String> {
    match &event.data {
        SessionEventData::Custom { name, data } if name == CONVERGE_EVENT => data
            .get("text")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        _ => None,
    }
}

/// 一轮互动在收束输入里的可读行（用户原话全量；助手只留要点）。
fn render_event(event: &SessionEvent) -> Option<String> {
    match &event.data {
        SessionEventData::UserMessage(message) => {
            let text = message.content.trim();
            (!text.is_empty()).then(|| format!("用户：{text}"))
        }
        SessionEventData::AssistantMessage { message, .. } => {
            // 收束输入读纯文本：块语法不进入提炼上下文。
            let text = crate::chat::blocks::to_plain_text(&message.text());
            let text = text.trim();
            (!text.is_empty()).then(|| format!("助手：{}", excerpt(text)))
        }
        _ => None,
    }
}

/// 截断到 [`REPLY_EXCERPT`] 字符（按字符数，不按字节）。
fn excerpt(text: &str) -> String {
    if text.chars().count() <= REPLY_EXCERPT {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(REPLY_EXCERPT).collect::<String>())
    }
}

/// 输入超 [`INPUT_CAP`] 时留头尾、中间省略。
fn cap_input(text: String) -> String {
    if text.chars().count() <= INPUT_CAP {
        return text;
    }
    let chars: Vec<char> = text.chars().collect();
    let head = 4_000;
    let tail = INPUT_CAP - head;
    format!(
        "{}\n……（中略）……\n{}",
        chars[..head].iter().collect::<String>(),
        chars[chars.len() - tail..].iter().collect::<String>()
    )
}

/// 一行块：空给「（无）」。
fn block(lines: &[String]) -> String {
    if lines.is_empty() {
        "（无）".to_string()
    } else {
        lines.join("\n")
    }
}

/// 解析提炼输出：非 `【支线】` 行拼成正文；`【支线】标签｜摘要` 行取成折叠摘要。
fn parse_distill(reply: &str) -> (String, HashMap<String, String>) {
    let mut body: Vec<&str> = Vec::new();
    let mut by_label: HashMap<String, String> = HashMap::new();
    for line in reply.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("【支线】") {
            if let Some((label, summary)) = rest.split_once('｜') {
                by_label.insert(label.trim().to_string(), summary.trim().to_string());
            }
            continue;
        }
        body.push(line);
    }
    (body.join("\n").trim().to_string(), by_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 提炼输出解析：正文 + `【支线】标签｜摘要` 行；缺行不影响正文。
    #[test]
    fn parse_distill_splits_body_and_branch_lines() {
        let reply = "用户对协程的困惑集中在 await 的时机。\n\n【支线】追问一｜讲清了 await 交还控制权\n【支线】追问二｜留下了事件循环调度的悬念\n";
        let (body, by_label) = parse_distill(reply);
        assert!(body.starts_with("用户对协程的困惑"));
        assert!(!body.contains("【支线】"), "摘要行不进正文");
        assert_eq!(
            by_label.get("追问一").map(String::as_str),
            Some("讲清了 await 交还控制权")
        );
        assert_eq!(by_label.len(), 2);

        let (body, by_label) = parse_distill("只有正文，没有支线行。");
        assert_eq!(body, "只有正文，没有支线行。");
        assert!(by_label.is_empty());
    }
}
