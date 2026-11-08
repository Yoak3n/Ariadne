//! 驱动器内部状态：中止句柄 / 相位 / 空闲闩 / 共享核心 `AgentCore`。

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cos::agent::{AbortSignal, Agent, AgentOptions, AgentStatus, AgentStatusPayload, Inbox};
use cos::core::{Context, ScopeKey, ScopeTarget};
use cos::llm::LlmAdapter;
use cos::session::{AbortCause, Session};
use thiserror::Error;
use tokio::sync::oneshot;

use super::agent::LoopAgent;
use super::nudge::WriteNudge;
use super::turn::kick;

/// 驱动器边界错误（内部使用；对外映射为日志与事件）。
#[derive(Debug, Error)]
pub(super) enum LoopError {
    /// 被取消。
    #[error("aborted")]
    Aborted,
    /// 相位非法（私有调用在非 running 相位执行）。
    #[error("not running")]
    NotRunning,
    /// LLM 适配器失败。
    #[error("llm: {0}")]
    Llm(#[from] cos::llm::LlmError),
    /// 其他失败。
    #[error("{0}")]
    Other(String),
}

/// 运行期取消句柄（标志 + 原因）。
#[derive(Default)]
pub(super) struct AbortHandle {
    aborted: AtomicBool,
    cause: Mutex<Option<AbortCause>>,
}

impl AbortHandle {
    pub(super) fn abort(&self, cause: AbortCause) {
        *self.cause.lock().unwrap() = Some(cause);
        self.aborted.store(true, Ordering::Release);
    }

    pub(super) fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::Acquire)
    }

    pub(super) fn cause(&self) -> Option<AbortCause> {
        self.cause.lock().unwrap().clone()
    }
}

/// 驱动器相位（照 dsh `Phase`）。
pub(super) enum Phase {
    /// 空闲（记录最近 turn）。
    Idle {
        /// 最近 turn 号。
        last_turn: u32,
    },
    /// 活动 turn 驱动器。
    Running {
        /// 当前 turn。
        turn: u32,
        /// 当前 step。
        step: u32,
        /// 本活动期的取消句柄。
        aborted: Arc<AbortHandle>,
    },
    /// 空闲期维护任务（公开状态仍为 idle；唤醒闩在收敛时重放）。
    Maintenance {
        /// 取消句柄。
        aborted: Arc<AbortHandle>,
        /// 任务侧取消信号。
        signal: AbortSignal,
        /// 维护期间收到的唤醒请求。
        wake_requested: bool,
        /// 最近 turn 号。
        last_turn: u32,
    },
}

/// 共享的活跃标志与空闲等待者（`when_idle` 的门闩）。
#[derive(Default)]
pub(super) struct IdleGate {
    pub(super) active: AtomicBool,
    pub(super) waiters: Mutex<Vec<oneshot::Sender<()>>>,
}

/// 驱动器共享状态（`LoopAgent` 克隆共享同一份）。
pub(super) struct AgentCore {
    pub(super) id: String,
    pub(super) options: AgentOptions,
    pub(super) session: Session,
    pub(super) inbox: Inbox,
    pub(super) agent_ctx: Context,
    pub(super) root: Context,
    pub(super) adapter: Arc<dyn LlmAdapter>,
    pub(super) phase: Arc<Mutex<Phase>>,
    pub(super) gate: Arc<IdleGate>,
    /// 回合取消通道（`false` = 本轮未取消）：驱动器复位 / 置位，工具经
    /// [`super::signal::RunSignal`] 订阅它做协作式收束。
    pub(super) cancel_tx: tokio::sync::watch::Sender<bool>,
    /// 落笔提醒策略（装配方给；`None` = 不提醒）。
    pub(super) write_nudge: Option<WriteNudge>,
    /// 同轮续跑请求（装配方置位，驱动器消费一次；见 [`super::ResumeTurn`]）。
    pub(super) resume: super::ResumeTurn,
    /// 本轮连续「只调工具、没写正文」的 step 数（写正文即清零，turn 开始清零）。
    pub(super) tool_only_steps: AtomicU32,
}

impl AgentCore {
    /// 置位取消（配合 `AbortHandle` 一起用：句柄管轮询，通道管等待）。
    pub(super) fn signal_cancel(&self) {
        let _ = self.cancel_tx.send(true);
    }

    /// 复位取消（新一轮开始）。
    pub(super) fn reset_cancel(&self) {
        let _ = self.cancel_tx.send(false);
    }

    /// 记一步「只调工具、没写正文」；返回该投递的落笔提醒（没有就 `None`）。
    ///
    /// 写正文即清零；计数与策略都住在核心状态里，`run_step` 只负责在工具跑完后投递。
    pub(super) fn note_text_step(&self, has_text: bool) -> Option<&'static str> {
        if has_text {
            self.tool_only_steps.store(0, Ordering::SeqCst);
            return None;
        }
        let count = self.tool_only_steps.fetch_add(1, Ordering::SeqCst) + 1;
        self.write_nudge.and_then(|policy| policy.message(count))
    }

    /// 等待取消置位（在途工具打断的 `select!` 用）。
    pub(super) async fn wait_cancelled(&self) {
        let mut rx = self.cancel_tx.subscribe();
        if *rx.borrow() {
            return;
        }
        // 发送端销毁（驱动器已回收）也当结束等待处理：不悬挂。
        let _ = rx.wait_for(|cancelled| *cancelled).await;
    }

    pub(super) fn scope_target(&self) -> ScopeTarget {
        ScopeTarget::Key(ScopeKey::new(format!("agent:{}", self.id)))
    }

    pub(super) fn emit<T: 'static + Send + Sync>(&self, name: &'static str, payload: T) {
        self.root
            .target(self.scope_target())
            .emit(name, Arc::new(payload));
    }

    pub(super) fn emit_status(&self, status: AgentStatus) {
        self.emit(
            "agent/status",
            AgentStatusPayload {
                agent_id: self.id.clone(),
                status,
            },
        );
    }

    pub(super) fn current_abort_handle(&self) -> Option<Arc<AbortHandle>> {
        match &*self.phase.lock().unwrap() {
            Phase::Running { aborted, .. } | Phase::Maintenance { aborted, .. } => {
                Some(aborted.clone())
            }
            Phase::Idle { .. } => None,
        }
    }

    pub(super) fn check_abort(handle: &AbortHandle) -> Result<(), LoopError> {
        if handle.is_aborted() {
            Err(LoopError::Aborted)
        } else {
            Ok(())
        }
    }

    /// 唤醒驱动器：idle → running（+状态事件）；维护期闩唤醒；活动期自取队列。
    pub(super) fn wake_driver(&self) {
        let mut phase = self.phase.lock().unwrap();
        match &mut *phase {
            Phase::Idle { last_turn } => {
                let handle = Arc::new(AbortHandle::default());
                *phase = Phase::Running {
                    turn: *last_turn,
                    step: 0,
                    aborted: handle,
                };
                // 同一把相位锁下复位取消通道：与 cancel 的「置位」严格串行，
                // 不会出现「刚复位就吃掉一次取消」的窗口。
                self.reset_cancel();
                drop(phase);
                self.gate.active.store(true, Ordering::SeqCst);
                self.emit_status(AgentStatus::Running);
                self.spawn_driver();
            }
            Phase::Running { .. } => { /* 活跃驱动器自己消费队列 */ }
            Phase::Maintenance { wake_requested, .. } => {
                *wake_requested = true;
            }
        }
    }

    /// 以发起者因果链派生驱动器任务。
    pub(super) fn spawn_driver(&self) {
        let core = self.clone_core();
        let agent: Arc<dyn Agent> = Arc::new(LoopAgent { core: core.clone() });
        tokio::spawn(cos::agent::with_initiator(agent, async move {
            kick(core).await;
        }));
    }

    pub(super) fn clone_core(&self) -> Arc<AgentCore> {
        Arc::new(AgentCore {
            id: self.id.clone(),
            options: self.options.clone(),
            session: self.session.clone(),
            inbox: self.inbox.clone(),
            agent_ctx: self.agent_ctx.clone(),
            root: self.root.clone(),
            adapter: self.adapter.clone(),
            phase: self.phase.clone(),
            gate: self.gate.clone(),
            cancel_tx: self.cancel_tx.clone(),
            write_nudge: self.write_nudge,
            resume: self.resume.clone(),
            tool_only_steps: AtomicU32::new(self.tool_only_steps.load(Ordering::Acquire)),
        })
    }

    /// 驱动器主体：turn 循环 + 收敛到 idle。
    pub(super) async fn drive(&self) {
        while let Ok(true) = self.turn().await {}
        {
            let mut phase = self.phase.lock().unwrap();
            let last_turn = match &*phase {
                Phase::Running { turn, .. } => *turn,
                _ => 0,
            };
            *phase = Phase::Idle { last_turn };
        }
        self.gate.active.store(false, Ordering::SeqCst);
        self.emit_status(AgentStatus::Idle);
        let waiters = std::mem::take(&mut *self.gate.waiters.lock().unwrap());
        for sender in waiters {
            let _ = sender.send(());
        }
    }
}
