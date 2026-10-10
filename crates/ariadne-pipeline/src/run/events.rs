//! 管线事件的出口与几个共用小件。
//!
//! 这些原本在 `cli/util.rs` 与 `cli/notes.rs` 里，只有 CLI 子命令用。
//! 线① 的编排（[`crate::research`]）从 `cli/` 搬到领域层后两边都要用，
//! 所以上移到 crate 根——**领域编排不该反向依赖 CLI**。
//!
//! `cli/mod.rs` 仍把 `emit` / `brief` re-export 给子命令，调用处不必改路径。
//!
//! 第二条出口（P4）：[`subscribe`] 让宿主（桌面端）把同一事件流投影出去——
//! 事件仍然先走 stdout（CLI 口径不变），订阅者只是额外收一份。
//! `ariadne-cli`（交付适配层，库外）也经这里的 [`emit`] / [`brief`] 写事件。

use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// 事件监听器（宿主投影用）。
type Listener = Arc<dyn Fn(&PipelineEvent) + Send + Sync>;

/// 订阅表（进程级；空表时不付任何额外代价）。
fn listeners() -> &'static Mutex<HashMap<u64, Listener>> {
    static LISTENERS: OnceLock<Mutex<HashMap<u64, Listener>>> = OnceLock::new();
    LISTENERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 订阅句柄：**Drop 即退订**（宿主跑完一轮后把句柄丢掉即可）。
pub struct Subscription {
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // 退订是尽力而为：锁中毒时不再制造二次 panic。
        if let Ok(mut map) = listeners().lock() {
            map.remove(&self.id);
        }
    }
}

/// 订阅管线事件（stdout 照旧，订阅者额外收一份）。
///
/// 返回句柄；Drop 即退订。重复订阅合法（各自一份）。
pub fn subscribe(listener: Listener) -> Subscription {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    listeners().lock().unwrap().insert(id, listener);
    Subscription { id }
}

/// 输出一条管线事件（stdout JSON Lines + 通知订阅者）。
pub fn emit(event: &PipelineEvent) {
    println!("{}", event.to_line());
    let snapshot: Vec<Listener> = listeners()
        .lock()
        .map(|map| map.values().cloned().collect())
        .unwrap_or_default();
    for listener in snapshot {
        listener(event);
    }
}

/// 输出一条 note 事件。
pub(crate) fn emit_note(stage: &'static str, message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage,
        message: message.into(),
    });
}

/// 截断摘要（信号明细用）。
pub fn brief(text: &str, limit: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= limit {
        t.to_string()
    } else {
        let head: String = t.chars().take(limit).collect();
        format!("{head}…")
    }
}

/// 会话事件流当前行数（行为信号的 `event_seq` 指针；读不到则 None）。
pub(crate) fn session_seq(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.lines().count().to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    /// 订阅收事件；句柄 Drop 后退订。
    ///
    /// 监听器按**唯一 stage 过滤**：测试并行跑在同一进程里，别的测试也会 emit——
    /// 不过滤的计数断言会被邻居干扰（这正是全局订阅表的代价，测法要跟上）。
    #[test]
    fn subscribers_receive_events_until_dropped() {
        const MARK: &str = "输出测试-退订";
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        let subscription = subscribe(Arc::new(move |event| {
            if matches!(event, PipelineEvent::Note { stage, .. } if *stage == MARK) {
                counter.fetch_add(1, Ordering::SeqCst);
            }
        }));

        emit_note(MARK, "第一条");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        drop(subscription);
        emit_note(MARK, "第二条");
        assert_eq!(hits.load(Ordering::SeqCst), 1, "退订后不再收");
    }

    /// 订阅者收到的就是同一事件（形状可序列化给宿主）。
    #[test]
    fn subscriber_sees_the_serialized_shape() {
        const MARK: &str = "输出测试-形状";
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let _subscription = subscribe(Arc::new(move |event| {
            if matches!(event, PipelineEvent::StageStart { stage } if *stage == MARK) {
                sink.lock().unwrap().push(event.to_line());
            }
        }));

        emit(&PipelineEvent::StageStart { stage: MARK });
        let lines = seen.lock().unwrap().clone();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("\"stage_start\""), "{}", lines[0]);
        assert!(lines[0].contains(MARK), "{}", lines[0]);
    }
}

/// 结构化管线事件（stdout JSON Lines；UI 阶段消费同一事件流）。
#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum PipelineEvent {
    /// 阶段开始。
    StageStart {
        /// 阶段标识。
        stage: &'static str,
    },
    /// 阶段结束。
    StageEnd {
        /// 阶段标识。
        stage: &'static str,
    },
    /// 阶段内进展（如"发现源 X → 提取 12 概念"）。
    Note {
        /// 阶段标识（装配等管线外环节用 "assemble"）。
        stage: &'static str,
        /// 进展说明。
        message: String,
    },
}

impl PipelineEvent {
    /// 序列化为一行 JSON（stdout 消费格式）。
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).expect("管线事件可序列化")
    }
}
