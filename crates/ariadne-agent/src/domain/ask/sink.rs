//! 提问通道：工具把表单交给宿主的 UI，UI 用 oneshot 回整张答案。

use tokio::sync::oneshot;

use super::contract::{AskAnswer, AskForm};

/// 宿主提供的提问通道（gpui 实现为事件 + oneshot 表；CLI 不挂这个工具）。
pub trait AskSink: Send + Sync {
    /// 发一张提问表单；返回答案接收端。宿主必须在用户提交/跳过/取消时回填。
    fn ask(&self, form: AskForm) -> oneshot::Receiver<AskAnswer>;
}
