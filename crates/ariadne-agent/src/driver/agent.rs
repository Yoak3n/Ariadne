//! `LoopAgent`：`Agent` 契约实现（inbox / 取消 / 空闲等待 / 维护任务）。

use std::sync::atomic::Ordering;
use std::sync::Arc;

use cos::agent::{
    AbortSignal, Agent, AgentError, AgentInboxPayload, AgentOptions, AgentStatus, InboxTarget,
    Maintenance,
};
use cos::core::Context;
use cos::llm::UserMessage;
use cos::session::{AbortCause, Session};
use futures::future::BoxFuture;

use super::core::{AbortHandle, AgentCore, Phase};
use super::util::wait_idle;

/// 默认 turn/step 驱动器（实现 [`Agent`]）。
#[derive(Clone)]
pub(super) struct LoopAgent {
    pub(super) core: Arc<AgentCore>,
}

impl Agent for LoopAgent {
    fn id(&self) -> &str {
        &self.core.id
    }

    fn options(&self) -> &AgentOptions {
        &self.core.options
    }

    fn session(&self) -> &Session {
        &self.core.session
    }

    fn ctx(&self) -> &Context {
        &self.core.agent_ctx
    }

    fn status(&self) -> AgentStatus {
        match &*self.core.phase.lock().unwrap() {
            Phase::Idle { .. } | Phase::Maintenance { .. } => AgentStatus::Idle,
            Phase::Running { .. } => AgentStatus::Running,
        }
    }

    fn send(&self, message: UserMessage, target: InboxTarget, wake: bool) {
        self.core.inbox.push(target, message.clone());
        self.core.emit(
            "agent/inbox/inserted",
            AgentInboxPayload {
                agent_id: self.core.id.clone(),
                message,
            },
        );
        if wake {
            self.core.wake_driver();
        }
    }

    fn followup(&self, message: UserMessage) {
        self.send(message, InboxTarget::NextTurn, true);
    }

    fn steer(&self, message: UserMessage) {
        self.send(message, InboxTarget::NextStep, true);
    }

    fn inject(&self, message: UserMessage) {
        self.send(message, InboxTarget::NextStep, false);
    }

    fn pending_count(&self) -> usize {
        self.core.inbox.next_turn_len() + self.core.inbox.next_step_len()
    }

    fn cancel_message(&self, id: &str) -> bool {
        self.core.inbox.remove_by_id(id)
    }

    fn has_queued_message(&self, id: &str) -> bool {
        self.core.inbox.contains_id(id)
    }

    fn cancel(&self, cause: AbortCause, keep_inbox: bool) {
        if !keep_inbox {
            self.core.inbox.clear();
        }
        let mut phase = self.core.phase.lock().unwrap();
        match &mut *phase {
            Phase::Running { aborted, .. } => {
                aborted.abort(cause);
                // 置位取消通道：在途工具经 RunSignal 协作收束（相位锁内，与复位串行）。
                self.core.signal_cancel();
            }
            Phase::Maintenance {
                aborted, signal, ..
            } => {
                aborted.abort(cause);
                signal.abort();
            }
            Phase::Idle { .. } => {}
        }
    }

    fn when_idle(&self) -> BoxFuture<'static, ()> {
        let gate = self.core.gate.clone();
        Box::pin(wait_idle(gate))
    }

    fn run_maintenance(&self, task: Maintenance) -> BoxFuture<'static, Result<(), AgentError>> {
        let core = self.core.clone_core();
        Box::pin(async move {
            let signal = {
                let mut phase = core.phase.lock().unwrap();
                match &*phase {
                    Phase::Idle { last_turn } => {
                        let signal = AbortSignal::new();
                        *phase = Phase::Maintenance {
                            aborted: Arc::new(AbortHandle::default()),
                            signal: signal.clone(),
                            wake_requested: false,
                            last_turn: *last_turn,
                        };
                        signal
                    }
                    _ => return Err(AgentError::Busy(core.id.clone())),
                }
            };
            core.gate.active.store(true, Ordering::SeqCst);
            task(signal).await;
            // 收敛：维护期闩的唤醒在 idle 后重放
            let wake_requested = {
                let mut phase = core.phase.lock().unwrap();
                let (last_turn, wake_requested) = match &*phase {
                    Phase::Maintenance {
                        last_turn,
                        wake_requested,
                        ..
                    } => (*last_turn, *wake_requested),
                    _ => (0, false),
                };
                *phase = Phase::Idle { last_turn };
                wake_requested
            };
            core.gate.active.store(false, Ordering::SeqCst);
            let waiters = std::mem::take(&mut *core.gate.waiters.lock().unwrap());
            for sender in waiters {
                let _ = sender.send(());
            }
            if wake_requested && core.inbox.has_pending() {
                core.wake_driver();
            }
            Ok(())
        })
    }
}
