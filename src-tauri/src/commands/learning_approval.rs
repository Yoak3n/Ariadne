//! 危险命令审批（线②）：当前 turn 的审批表 + 前端回决议的命令。
//!
//! 一次只允许一个待确认的命令展示给用户；新 turn 开始时替换掉旧表。
//! 桌面端没有「总是允许」——每条危险命令单独确认。

use std::sync::{Arc, Mutex};

use ariadne_pipeline::run::approval::{ApprovalBroker, ApprovalContext, ApprovalSink, ShellPolicy};
use tauri::{AppHandle, Emitter};

/// 当前 turn 的审批表（`learning_approve` 从这里取）。
static CURRENT: Mutex<Option<Arc<ApprovalBroker>>> = Mutex::new(None);

/// 给一次 turn 建审批接线：事件发到 `chat://approval`。
pub fn context(app: &AppHandle) -> ApprovalContext {
    let broker = Arc::new(ApprovalBroker::new());
    if let Ok(mut slot) = CURRENT.lock() {
        *slot = Some(broker.clone());
    }
    let emitter = app.clone();
    let sink: ApprovalSink = Arc::new(move |prompt| {
        let _ = emitter.emit("chat://approval", prompt);
    });
    ApprovalContext {
        broker,
        sink: Some(sink),
        policy: ShellPolicy::default(),
    }
}

/// 前端对一条待确认命令的决议。
#[tauri::command]
pub fn learning_approve(call_id: String, allow: bool) -> Result<(), String> {
    let broker = CURRENT
        .lock()
        .map_err(|_| "审批状态锁不可用".to_string())?
        .clone()
        .ok_or_else(|| "当前没有待确认的命令".to_string())?;
    if broker.resolve(&call_id, allow) {
        Ok(())
    } else {
        Err("这条命令已经失效或不存在".to_string())
    }
}
