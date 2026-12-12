//! 一轮里的**步明细**：每一步的思考文本 + 工具调用与结果（会话树投影的折叠层）。
//!
//! 只做「事件 → 每轮每步」这一件事，切轮与插点在 [`super`]：
//! 信封上的 `turn` / `step` 分组；思考取 `assistant/message` 的 thinking 块
//! （[`cos::llm::AssistantMessage::text`] 把它丢掉了，所以要从内容块里自己捞）；
//! 工具调用与结果按 `callId` 配对。
//!
//! **截断在投影里做**：这份形状随 `learning_session_turns` 整个过 IPC，而工具结果
//! 可能是整页正文（抓取类工具），不截断会把消息撑到 MB 级。上限取够读一屏的量——
//! UI 是折叠展示，「读全文」不是这里的职责。

use std::collections::BTreeMap;

use cos::llm::ContentBlock;
use cos::session::{SessionEvent, SessionEventData};
use serde::Serialize;

/// 思考文本的截断上限（字符）。
pub(super) const THINKING_CAP: usize = 1_200;
/// 工具调用参数的截断上限（字符）。
pub(super) const ARGUMENT_CAP: usize = 300;
/// 工具调用的人话说明上限（字符）。
pub(super) const NOTE_CAP: usize = 200;
/// 工具结果的截断上限（字符）。
pub(super) const RESULT_CAP: usize = 800;

/// 一步：一次模型调用 + 它发起的工具调用。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnStep {
    /// 步号（轮内，从 1 起）。
    pub step: u32,
    /// 这一步的思考文本（多个 thinking 块按序拼接；没有则 `None`）。
    pub thinking: Option<String>,
    /// 这一步发起的工具调用（按调用顺序）。
    pub calls: Vec<StepCall>,
}

/// 一次工具调用（参数与结果都截断后带上）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepCall {
    /// 调用 id（与结果配对）。
    pub id: String,
    /// 工具名。
    pub name: String,
    /// 模型产出的原始 JSON 参数字符串（截断）。
    pub arguments: String,
    /// 模型写的一句人话（`note` 参数；没写就没有）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// 结果文本（截断）；`None` = 还没回来（中断 / 崩溃）。
    pub result: Option<String>,
    /// 这次调用以错误收场（含被中断）。
    pub error: bool,
}

/// 收集一条分支里每轮的步明细（轮号 → 步列表）。
///
/// 只有**有东西可折**的步才出现（有思考或有工具调用）——纯正文的步不进投影。
pub(super) fn collect(
    events: &[SessionEvent],
    branch: Option<&str>,
) -> BTreeMap<u32, Vec<TurnStep>> {
    let mut drafts: BTreeMap<u32, BTreeMap<u32, DraftStep>> = BTreeMap::new();
    for event in events.iter().filter(|e| e.branch.as_deref() == branch) {
        match &event.data {
            SessionEventData::AssistantMessage {
                turn,
                step,
                message,
                ..
            } => {
                let thinking = message
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Thinking { text } => Some(text.as_str()),
                        ContentBlock::Text { .. } | ContentBlock::ToolUse { .. } => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !thinking.trim().is_empty() {
                    let slot = draft(&mut drafts, *turn, *step);
                    if !slot.thinking.is_empty() {
                        slot.thinking.push_str("\n\n");
                    }
                    slot.thinking.push_str(&thinking);
                }
            }
            SessionEventData::ToolCall {
                turn,
                step,
                call_id,
                name,
                arguments,
            } => {
                let slot = draft(&mut drafts, *turn, *step);
                slot.calls.push(DraftCall {
                    id: call_id.clone(),
                    name: name.clone(),
                    arguments: arguments.clone(),
                    note: note_of(arguments),
                    result: None,
                    error: false,
                });
            }
            SessionEventData::ToolResult {
                turn,
                call_id,
                message,
                error,
                ..
            } => {
                // 配对只在本轮内找：驱动器先写 `tool/call` 再写 `tool/result`，
                // 找不到的（残缺日志）不硬造一条假调用。
                if let Some(call) = drafts.get_mut(turn).and_then(|steps| {
                    steps
                        .values_mut()
                        .flat_map(|step| step.calls.iter_mut())
                        .find(|call| call.id == *call_id)
                }) {
                    call.result = Some(message.content.clone());
                    call.error = error.is_some();
                }
            }
            _ => {}
        }
    }

    drafts
        .into_iter()
        .map(|(turn, steps)| {
            let steps = steps
                .into_iter()
                .map(|(step, draft)| TurnStep {
                    step,
                    thinking: (!draft.thinking.trim().is_empty())
                        .then(|| clip(&draft.thinking, THINKING_CAP)),
                    calls: draft
                        .calls
                        .into_iter()
                        .map(|call| StepCall {
                            arguments: clip(&call.arguments, ARGUMENT_CAP),
                            note: call.note,
                            result: call.result.as_deref().map(|text| clip(text, RESULT_CAP)),
                            id: call.id,
                            name: call.name,
                            error: call.error,
                        })
                        .collect(),
                })
                .collect();
            (turn, steps)
        })
        .collect()
}

/// 半成品：思考累积到收尾才截断（中途截会把「…」插在正文中间）。
#[derive(Default)]
struct DraftStep {
    thinking: String,
    calls: Vec<DraftCall>,
}

/// 半成品：结果与参数同理，收尾统一截断。
struct DraftCall {
    id: String,
    name: String,
    arguments: String,
    note: Option<String>,
    result: Option<String>,
    error: bool,
}

/// 取（必要时建）某一轮某一格的半成品。
fn draft(
    drafts: &mut BTreeMap<u32, BTreeMap<u32, DraftStep>>,
    turn: u32,
    step: u32,
) -> &mut DraftStep {
    drafts.entry(turn).or_default().entry(step).or_default()
}

/// 按**字符**截断到 `cap`，截了就在末尾给省略号（字节切会切碎中文）。
fn clip(text: &str, cap: usize) -> String {
    if text.chars().count() <= cap {
        return text.to_string();
    }
    format!("{}…", text.chars().take(cap).collect::<String>())
}

/// 从原始参数 JSON 里取模型写的 `note`；解析不了/没写/空白都当没有。
fn note_of(arguments: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(arguments).ok()?;
    let note = value.get("note")?.as_str()?.trim();
    if note.is_empty() {
        return None;
    }
    Some(clip(note, NOTE_CAP))
}
