//! 线① 的单阶段一轮：跑一轮 + 空正文兜底 + 阶段行为信号。
//!
//! 从 `cli/generate_stages.rs` 搬到线① 领域模块（编排不再住在 CLI 目录）。

use std::sync::Arc;

use cos::agent::Agent;
use cos::{run_turn, UserMessage};

use super::task::stage_task;
use crate::calibration::Calibration;
use crate::db::StateDb;
use crate::output::{brief, emit_note, session_seq};
use crate::pipeline::Stage;

/// 一个阶段跑完的产物。
pub(super) struct StageOutcome {
    /// 模型正文（build 阶段要拿它解图谱 JSON）。
    pub reply: String,
}

/// 阶段信号要落到哪张库、哪个领域、哪个会话文件（行为信号的 event_seq 指针）。
pub(super) struct StageSink<'a> {
    /// 状态库。
    pub db: &'a StateDb,
    /// 领域行 id。
    pub domain_id: &'a str,
    /// 会话事实源路径（取当前行数当指针）。
    pub session_path: &'a str,
    /// 取消标志（桌面端「停止」；`run_turn` 靠它把取消传给驱动器）。
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
}

/// 跑一个阶段的一轮，并把工具轨迹 / 回复 / 行为信号都接出去。
///
/// 空正文兜底：`deepseek-v4.1-flash` 偶发只推演不落正文（仅 thinking 块即结束），
/// 所以空正文时催一次重试。
pub(super) async fn run_stage_once(
    agent: &Arc<dyn Agent>,
    sink: &StageSink<'_>,
    domain: &str,
    stage: Stage,
    calibration: &Calibration,
) -> StageOutcome {
    let id = stage.id();
    let mut summary = run_turn(
        agent,
        UserMessage::new(stage_task(domain, stage, calibration)),
        sink.cancel.as_ref(),
    )
    .await;
    if summary.error.is_none() && summary.reply.trim().is_empty() {
        emit_note(id, "正文为空（模型仅推演未落正文），催促重试一次");
        summary = run_turn(
            agent,
            UserMessage::new("请把上一步的结论以正文形式完整输出（不要只在思考中推演）。"),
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

    // 行为信号接线：消歧 / 校准阶段问出的问题（指回事件流行号）
    if matches!(stage, Stage::Disambiguate | Stage::Calibrate) {
        let detail = brief(&summary.reply, 120);
        if !detail.is_empty() {
            let seq = session_seq(sink.session_path);
            let _ = sink.db.record_signal(
                sink.domain_id,
                "question_asked",
                Some(id),
                &detail,
                seq.as_deref(),
            );
        }
    }
    StageOutcome {
        reply: summary.reply,
    }
}
