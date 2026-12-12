//! 生成中的**过程活动**出口：推理增量 + 每一次工具开始/结束（桌面端等待期据此上屏）。
//!
//! 与 [`super::stream`] 的分工：那里转的是**正文**（这一轮的产出本身，轮末由会话投影
//! 还原成卡片正文）；这里转的是「**正在发生什么**」——等待期没有正文可看，能看的
//! 就是这两种。活动只在生成期上屏，轮末即退场（事实源仍是会话日志：投影里的
//! 「N 步 · M 次工具」明细才是留下来的那份）。
//!
//! 为什么思考走适配器、工具走事件：
//! - 思考是 LLM 流里的分片（`ChunkDelta::Thinking`），只有包在适配器外才看得到——
//!   由 [`super::stream::TeeAdapter`] 转出；
//! - 工具往返发生在驱动器里，而 cos 已开放两个公开事件点——`tools/pre-execute`
//!   （执行前，waterfall）与 `tools/result`（结果入账后的实时通知，emit）——
//!   所以这里只在装配根上挂监听器，**能力层 / 驱动器一行不用改**。
//!
//! 监听器的寿命 = [`ActivityFace`] 的寿命：**drop 即卸载**（同
//! `ariadne_agent::driver::scope::ParentScope` 的口径），调用方把它拿住到这一轮结束。

use std::sync::Arc;

use cos::core::{Context, EventPayload};
use cos::tools::{PreDecision, ToolResultPayload, ToolRun};

/// 过程活动出口：生成期间每发生一件事回调一次。
pub type ActivitySink = Arc<dyn Fn(&Activity) + Send + Sync>;

/// 工具参数在线上只留一段预览：`write_card` 那种长正文不进事件。
const ARGUMENT_CAP: usize = 160;
/// 工具自己写的「这一步在做什么」最多留这么多字符。
const NOTE_CAP: usize = 200;

/// 一条过程活动。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Activity {
    /// 推理增量（`reasoning_content`；与正文分开到达）。
    Thinking {
        /// 思考增量。
        text: String,
    },
    /// 某个工具开始执行（参数已截断）。
    ToolStart {
        /// 调用 id（`tool_done` 靠它配对）。
        id: String,
        /// 工具名。
        name: String,
        /// 参数预览（见 [`ARGUMENT_CAP`]）。
        arguments: String,
        /// 模型写的一句人话（`note` 参数；没写就没有）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// 某个工具结束（`ok=false` 含失败、被拒与被中断）。
    ToolDone {
        /// 调用 id。
        id: String,
        /// 是否成功。
        ok: bool,
    },
}

impl Activity {
    /// 序列化为端上消费的一行 JSON（同 [`super::stream::SectionPhase::to_line`] 的口径）。
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).expect("活动可序列化")
    }
}

/// 工具活动的接线面（寿命载体：drop 即卸载）。
pub struct ActivityFace {
    /// 监听器归注册 fiber；持有 ctx = 监听器活着（cos 的 fiber 卸载逆序回滚）。
    _ctx: Context,
}

/// 在装配根上挂「工具开始 / 结束」的监听：`sink` 收到每一次工具往返。
///
/// - `tools/pre-execute`（waterfall）：工具**执行前**的分发点。我们只旁听——
///   调 `next()` 原样放行，不改变任何决策（链尾默认 `Allow`）；
/// - `tools/result`（emit）：结果入账后驱动器发出的实时通知。
///
/// 必须在第一次跑 turn 之前调用；返回的 [`ActivityFace`] 要拿住到这一轮跑完。
pub fn attach_tool_activity(root: &Context, sink: ActivitySink) -> Result<ActivityFace, String> {
    let ctx = root.fork();
    let started = sink.clone();
    ctx.on_waterfall::<ToolRun, PreDecision>("tools/pre-execute", move |decision| {
        let run = decision.value();
        started(&Activity::ToolStart {
            id: run.call_id.clone(),
            name: run.name.clone(),
            arguments: argument_preview(&run.arguments.to_string()),
            note: note_of(&run.arguments),
        });
        Box::pin(async move { decision.next().await })
    })
    .map_err(|error| format!("工具活动监听注册失败（tools/pre-execute）: {error}"))?;
    ctx.on("tools/result", move |payload: &EventPayload| {
        if let Some(result) = payload.downcast_ref::<ToolResultPayload>() {
            sink(&Activity::ToolDone {
                id: result.call_id.clone(),
                ok: !result.is_error,
            });
        }
    })
    .map_err(|error| format!("工具活动监听注册失败（tools/result）: {error}"))?;
    Ok(ActivityFace { _ctx: ctx })
}

/// 参数预览：截到 [`ARGUMENT_CAP`] 个**字符**（按字符不按字节——中文不劈半个）。
fn argument_preview(arguments: &str) -> String {
    if arguments.chars().count() <= ARGUMENT_CAP {
        return arguments.to_string();
    }
    let mut out: String = arguments.chars().take(ARGUMENT_CAP).collect();
    out.push('…');
    out
}

/// 模型写的那句人话：`note` 参数，去空白、按字符截断；没写就是 `None`。
fn note_of(arguments: &serde_json::Value) -> Option<String> {
    let note = arguments.get("note")?.as_str()?.trim();
    if note.is_empty() {
        return None;
    }
    if note.chars().count() <= NOTE_CAP {
        return Some(note.to_string());
    }
    let mut out: String = note.chars().take(NOTE_CAP).collect();
    out.push('…');
    Some(out)
}

#[cfg(test)]
#[path = "activity_unit_tests.rs"]
mod tests;
