//! 一轮对话的取消 watcher：把界面的「停止」接到 `Agent::cancel`。
//!
//! 取消是协作式的：置位后工具经 `RunSignal` 收束，驱动器还有宽限硬弃兜底。
//! watcher 只在收到 true 时调一次，不重复。

use std::sync::Arc;

use cos::agent::Agent;
use cos::session::AbortCause;
use tokio::sync::watch;

/// 起一个 watcher；`None` 表示这一轮没有取消通道。
///
/// 返回的句柄在轮末 abort 掉，避免任务挂到下一轮。
pub(super) fn watch_cancel(
    cancel: Option<watch::Receiver<bool>>,
    agent: Arc<dyn Agent>,
) -> Option<tokio::task::JoinHandle<()>> {
    let mut rx = cancel?;
    if *rx.borrow() {
        agent.cancel(AbortCause::User, false);
        return None;
    }
    Some(tokio::spawn(async move {
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                agent.cancel(AbortCause::User, false);
                break;
            }
        }
    }))
}
