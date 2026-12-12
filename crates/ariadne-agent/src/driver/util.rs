//! 驱动器小件：任务入口 / 参数解析 / 空闲等待。
//!
//! 从 `turn.rs` 拆出（文件硬限 500 行）：这些是 turn/step 循环之外的工具函数。

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tokio::sync::oneshot;

use super::core::{AgentCore, IdleGate};

/// 驱动器任务入口：循环 + 收敛。
pub(super) async fn kick(core: Arc<AgentCore>) {
    core.drive().await;
}

/// 解析模型产出的参数（同 dsh `parseArguments`）：空串 → `{}`，非法 JSON → 原串文本。
pub(super) fn parse_arguments(raw: &str) -> serde_json::Value {
    if raw.trim().is_empty() {
        return serde_json::json!({});
    }
    serde_json::from_str(raw).unwrap_or(serde_json::Value::String(raw.to_string()))
}

/// 等待活跃标志清除（`when_idle` 的实现）。
pub(super) async fn wait_idle(gate: Arc<IdleGate>) {
    loop {
        if !gate.active.load(Ordering::Acquire) {
            return;
        }
        let (sender, receiver) = oneshot::channel();
        {
            let mut waiters = gate.waiters.lock().unwrap();
            if !gate.active.load(Ordering::Acquire) {
                return;
            }
            waiters.push(sender);
        }
        let _ = receiver.await;
    }
}
