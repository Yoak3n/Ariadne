//! 回合取消信号（服务）：把「父级 / 用户取消」带进工具内部，让**在途工具协作收束**。
//!
//! 驱动器每条运行轮开始复位、取消时置位（`AgentCore::cancel_tx`）；工具经
//! `ctx.get::<RunSignal>()` 取它做 `select!`——父取消时立刻停下手里的活并收尾
//! （子 agent 用 `AbortCause::Parent` 取消，见 `research/fanout.rs`）。
//!
//! 拿不到这个服务（如领域工具的单测）＝ 没有取消渠道：按旧行为跑完即可，
//! 驱动器侧还有宽限后硬弃兜底（见 `driver/turn.rs`）。

use tokio::sync::watch;

/// 回合取消信号（可克隆；订阅的是同一个取消通道）。
#[derive(Clone)]
pub struct RunSignal {
    rx: watch::Receiver<bool>,
}

impl RunSignal {
    /// 由取消通道的接收端构造（驱动器装配用；测试要自己造取消渠道也走它）。
    ///
    /// 业务侧只读（[`RunSignal::is_cancelled`] / [`RunSignal::cancelled`]）——
    /// 置位是驱动器的职责。
    pub fn from_receiver(rx: watch::Receiver<bool>) -> Self {
        Self { rx }
    }

    /// 当前是否已取消。
    pub fn is_cancelled(&self) -> bool {
        *self.rx.borrow()
    }

    /// 等待取消（已取消则立即返回）。
    ///
    /// 发送端销毁也当「结束等待」处理：宁可让工具继续跑，也不悬挂。
    pub async fn cancelled(&mut self) {
        if *self.rx.borrow() {
            return;
        }
        let _ = self.rx.wait_for(|cancelled| *cancelled).await;
    }
}

impl cos::core::Service for RunSignal {
    const NAME: &'static str = "ariadne-run-signal";
}
