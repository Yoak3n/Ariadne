//! 线② 实时出口的 IPC 适配：把管线的三个 sink（正文增量 / 过程活动 / 换节阶段）接到 Tauri 事件上。
//!
//! 三条都是**旁路**：一轮的最终结果照旧由命令返回值给（`ChatTurn` / `SectionTurn`），
//! 前端只拿它们做等待期间的实时显示。轮末由前端清空，正文以投影为准——
//! 事件丢了不影响落库，所以这里不重试、不报错。

use std::sync::Arc;

use ariadne_pipeline::run::{Activity, ActivitySink, DeltaSink, PhaseSink, SectionPhase};
use tauri::{AppHandle, Emitter};

/// 正文增量事件名（载荷是一段正文，不是整个回复）。
pub const DELTA_EVENT: &str = "chat://delta";
/// 过程活动事件名（载荷是一行 JSON：思考增量 / 工具开始与结束）。
pub const ACTIVITY_EVENT: &str = "chat://activity";
/// 换节阶段事件名（载荷是一行 JSON：收束到第几层 / 开始生成）。
pub const PHASE_EVENT: &str = "chat://phase";

/// 造一个把正文增量发成事件的 sink。
pub fn delta_sink(app: &AppHandle) -> DeltaSink {
    let emitter = app.clone();
    Arc::new(move |text: &str| {
        // 窗口已关时发不出去：增量只是显示，不该让一轮生成失败
        let _ = emitter.emit(DELTA_EVENT, text.to_string());
    })
}

/// 造一个把过程活动发成事件的 sink（思考增量 / 工具往返；对应管线的 `Activity`）。
pub fn activity_sink(app: &AppHandle) -> ActivitySink {
    let emitter = app.clone();
    Arc::new(move |activity: &Activity| {
        let _ = emitter.emit(ACTIVITY_EVENT, activity.to_line());
    })
}

/// 造一个把换节阶段发成事件的 sink。
pub fn phase_sink(app: &AppHandle) -> PhaseSink {
    let emitter = app.clone();
    Arc::new(move |phase: &SectionPhase| {
        let _ = emitter.emit(PHASE_EVENT, phase.to_line());
    })
}
