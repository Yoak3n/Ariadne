//! 危险命令的审批：工具侧发请求 → 宿主（桌面弹窗 / CLI）回允许或拒绝。
//!
//! 没有新的 approval 服务：broker 就是一张 `call_id -> oneshot` 的表，
//! 工具在 `Confirm` 档等它；宿主拿到 `ApprovalPrompt` 后调用 [`ApprovalBroker::resolve`]。
//! 等待随工具 future 一起被取消（驱动器宽限后硬弃），超时按拒绝处理。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::oneshot;

/// 一条待确认的命令（宿主展示给用户）。
#[derive(Debug, Clone, Serialize)]
pub struct ApprovalPrompt {
    /// 工具调用 id（宿主回传时用）。
    pub call_id: String,
    /// 要执行的命令。
    pub command: String,
    /// 工作目录。
    pub cwd: String,
    /// 为什么需要确认。
    pub reason: String,
    /// 这条即使在「完全访问」下也必须人工确认（提权 / 关机重启 / 起 shell）。
    pub always_ask: bool,
}

/// 宿主侧的提示出口（桌面端转 `chat://approval`；CLI 打印并自动决议）。
pub type ApprovalSink = Arc<dyn Fn(ApprovalPrompt) + Send + Sync>;

/// 审批表：工具等，宿主回。
#[derive(Default)]
pub struct ApprovalBroker {
    pending: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl ApprovalBroker {
    /// 空表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 发一条待确认请求并等待；超时 / 宿主没回 → false（拒绝）。
    pub async fn ask(
        &self,
        prompt: ApprovalPrompt,
        sink: Option<&ApprovalSink>,
        timeout: Duration,
    ) -> bool {
        let (sender, receiver) = oneshot::channel();
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(prompt.call_id.clone(), sender);
        }
        if let Some(sink) = sink {
            sink(prompt.clone());
        }
        let allow = tokio::time::timeout(timeout, receiver)
            .await
            .ok()
            .and_then(|result| result.ok())
            .unwrap_or(false);
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(&prompt.call_id);
        }
        allow
    }

    /// 宿主决议；返回是否命中了一条待确认请求。
    pub fn resolve(&self, call_id: &str, allow: bool) -> bool {
        let sender = self
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.remove(call_id));
        match sender {
            Some(sender) => sender.send(allow).is_ok(),
            None => false,
        }
    }

    /// 当前待确认条数（测试 / 诊断用）。
    pub fn pending(&self) -> usize {
        self.pending
            .lock()
            .map(|pending| pending.len())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn prompt(call_id: &str) -> ApprovalPrompt {
        ApprovalPrompt {
            call_id: call_id.into(),
            command: "rm book.md".into(),
            cwd: "/course".into(),
            reason: "可能改动文件".into(),
            always_ask: false,
        }
    }

    #[tokio::test]
    async fn resolve_allows_the_waiting_tool() {
        let broker = Arc::new(ApprovalBroker::new());
        let waiter = {
            let broker = broker.clone();
            tokio::spawn(
                async move { broker.ask(prompt("c1"), None, Duration::from_secs(5)).await },
            )
        };
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(broker.pending(), 1);
        assert!(broker.resolve("c1", true));
        assert!(waiter.await.unwrap());
        assert_eq!(broker.pending(), 0);
    }

    #[tokio::test]
    async fn timeout_is_a_denial() {
        let broker = ApprovalBroker::new();
        let allowed = broker
            .ask(prompt("c2"), None, Duration::from_millis(20))
            .await;
        assert!(!allowed);
        assert_eq!(broker.pending(), 0);
    }

    #[tokio::test]
    async fn sink_receives_the_prompt() {
        let broker = Arc::new(ApprovalBroker::new());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink: ApprovalSink = {
            let seen = seen.clone();
            Arc::new(move |prompt| seen.lock().unwrap().push(prompt.call_id))
        };
        let task = {
            let broker = broker.clone();
            let sink = sink.clone();
            tokio::spawn(async move {
                broker
                    .ask(prompt("c3"), Some(&sink), Duration::from_secs(1))
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(10)).await;
        broker.resolve("c3", false);
        assert!(!task.await.unwrap());
        assert_eq!(seen.lock().unwrap().as_slice(), ["c3"]);
    }
}
