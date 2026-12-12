//! 线① 的单阶段一轮：跑一轮 + 空正文兜底 + 阶段行为信号。
//!
//! 从 `cli/generate_stages.rs` 搬到线① 领域模块（编排不再住在 CLI 目录）。

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use cos::agent::Agent;
use cos::{run_turn, UserMessage};

use super::references::ReferenceEntry;
use super::task::stage_task;
use crate::db::StateDb;
use crate::run::Stage;
use crate::run::{brief, emit_note};

/// 一个阶段跑完的产物。
pub(super) struct StageOutcome {
    /// 模型正文（build 阶段要拿它解图谱 JSON）。
    pub reply: String,
}

/// 阶段信号要落到哪张库、哪个领域、哪个会话（行为信号的 event_seq 指针）。
pub(super) struct StageSink<'a> {
    /// 状态库。
    pub db: &'a StateDb,
    /// 领域行 id。
    pub domain_id: &'a str,
    /// 本阶段会话 id（拆会话后指针要带它，否则只存行号会指错文件）。
    pub session_id: &'a str,
    /// 本阶段会话（`last_seq` 即行为信号指针的行号）。
    pub session: &'a cos::session::Session,
    /// 取消标志（桌面端「停止」；`run_turn` 靠它把取消传给驱动器）。
    pub cancel: Option<Arc<AtomicBool>>,
}

impl StageSink<'_> {
    /// 行为信号的 `event_seq`：`<会话 id>#<行号>`。
    ///
    /// 阶段/步骤各一个会话文件后，裸行号不再唯一；前缀让回溯能定位到文件。
    pub(super) fn event_seq(&self) -> String {
        format!("{}#{}", self.session_id, self.session.last_seq())
    }
}

/// 一次阶段任务的上下文（domain / workspace / references / brief / framework）。
pub(super) struct StageContext<'a> {
    /// 课程键（学习需求）。
    pub(super) domain: &'a str,
    /// 工作区绝对路径（fs 工具的根/说明）。
    pub(super) workspace: &'a str,
    /// 本轮参考资料。
    pub(super) references: &'a [ReferenceEntry],
    /// 澄清后的学习需求（可空）。
    pub(super) brief: &'a str,
    /// 用户框架摘要（空图 / 生成模式为空）。
    pub(super) framework: &'a str,
}

/// 跑一个阶段的一轮，并把工具轨迹 / 回复 / 行为信号都接出去。
///
/// 空正文兜底：`deepseek-v4.1-flash` 偶发只推演不落正文（仅 thinking 块即结束），
/// 所以空正文时催一次重试。
pub(super) async fn run_stage_once(
    agent: &Arc<dyn Agent>,
    sink: &StageSink<'_>,
    stage: Stage,
    fetched_urls: &[String],
    ctx: &StageContext<'_>,
    extra: &str,
) -> StageOutcome {
    let id = stage.id();
    let summary = run_stage_message(
        agent,
        sink,
        id,
        stage_task(
            ctx.domain,
            stage,
            fetched_urls,
            ctx.workspace,
            ctx.references,
            ctx.brief,
            ctx.framework,
            extra,
        ),
    )
    .await;

    // 行为信号接线：消歧阶段问出的问题（指回事件流行号）
    if matches!(stage, Stage::Disambiguate) {
        let detail = brief(&summary.reply, 120);
        if !detail.is_empty() {
            let seq = sink.event_seq();
            let _ = sink.db.record_signal(
                sink.domain_id,
                "question_asked",
                Some(id),
                &detail,
                Some(&seq),
            );
        }
    }
    summary
}

/// 跑一轮任意消息，并把工具轨迹 / 回复 / 失败都接出去。
///
/// 空正文兜底 + 网络错误重试：`deepseek-v4.1-flash` 偶发只推演不落正文（仅
/// thinking 块即结束）；网关偶发瞬时连接错误（deliver 阶段实见）。两者都值得
/// 立即重试一次——失败原因写进催促消息，模型/调用方看得见。
///
/// 与 [`run_stage_once`] 分开：构建阶段被工具层驳回后，要用**违规清单**构造
/// 下一轮消息（打回重做），走的是同一个出口。
pub(super) async fn run_stage_message(
    agent: &Arc<dyn Agent>,
    sink: &StageSink<'_>,
    id: &'static str,
    message: String,
) -> StageOutcome {
    let mut summary = run_turn(agent, UserMessage::new(message), sink.cancel.as_ref()).await;
    let retry_hint = if summary.error.is_some() {
        format!(
            "（上一轮模型调用失败：{}）",
            summary.error.as_deref().unwrap_or("未知")
        )
    } else {
        String::new()
    };
    if summary.reply.trim().is_empty() {
        emit_note(
            id,
            if summary.error.is_some() {
                "模型调用失败（可能是瞬时网络错误），重试一次"
            } else {
                "正文为空（模型仅推演未落正文），催促重试一次"
            },
        );
        summary = run_turn(
            agent,
            UserMessage::new(format!(
                "请把上一步的结论以正文形式完整输出（不要只在思考中推演）。{retry_hint}"
            )),
            sink.cancel.as_ref(),
        )
        .await;
    }
    if let Some(error) = &summary.error {
        emit_note(id, format!("阶段失败: {error}"));
    }
    for trace in &summary.tool_trace {
        emit_note(id, format!("工具轨迹: {trace}"));
    }
    emit_note(
        id,
        format!(
            "回复（{} 字符）: {}",
            summary.reply.chars().count(),
            summary.reply
        ),
    );

    StageOutcome {
        reply: summary.reply,
    }
}
