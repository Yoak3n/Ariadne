//! Ariadne 自有 turn/step 驱动器（cos-agent-loop 的移植，注册为 `ariadne-loop`）。
//!
//! 上游语义权威参考：`cos/crates/cos-agent-loop/src/lib.rs`。
//!
//! 状态机：`wake_driver` → `kick` → `turn`（turn/start 日志 →
//! pre-step waterfall → step：request/header 日志 → stream → assistant/chunk 逐条 →
//! assistant/message 日志 → turn/end 日志）。**每步先写日志再行动**（唯一事实源）。
//!
//! 与上游的差别：只有驱动 id（`loop` → `ariadne-loop`），语义保持一致，
//! 以便现有的 SessionEvent 词汇 / CLI / UI 无需改动。
//!
//! 拆分：内部状态在 `core`，turn/step 推进在 `turn`，`Agent` 契约实现在 `agent`；
//! 本文件只放驱动 id 与工厂注册。

#![warn(missing_docs)]

mod agent;
mod core;
mod turn;

use std::sync::{Arc, Mutex};

use cos::agent::{Agent, AgentError, AgentFactory, CreateAgentOptions, Inbox};
use cos::core::{Context, ScopeKey};
use cos::session::Session;
use futures::future::BoxFuture;

use agent::LoopAgent;
use core::{AgentCore, IdleGate, Phase};

/// 默认工厂：`ctx.agents` 注册的创建入口。
#[derive(Default)]
pub struct LoopFactory;

/// Ariadne agent 驱动 id（`RunConfig.agent_driver` 选择键；宿主锚点用）。
pub const ARIADNE_LOOP_DRIVER_ID: &str = "ariadne-loop";

/// 驱动工厂构建函数（`agent_factory!` 注册）：配置忽略 → [`LoopFactory`]。
pub fn build_ariadne_loop(
    _config: &serde_json::Value,
) -> Result<Arc<dyn AgentFactory>, AgentError> {
    Ok(Arc::new(LoopFactory))
}

cos::agent::agent_factory!("ariadne-loop", build_ariadne_loop);

/// 链接锚点：引用驱动工厂函数（真实符号，而非被内联的常量），
/// 保证 `agent_factory!` 的 inventory 静态注册表被链入最终二进制。
/// 装配前调 [`crate::anchor`]。
pub fn anchor() -> &'static str {
    let _ = build_ariadne_loop
        as fn(&serde_json::Value) -> Result<Arc<dyn AgentFactory>, AgentError>;
    ARIADNE_LOOP_DRIVER_ID
}

impl AgentFactory for LoopFactory {
    fn create(
        &self,
        root: &Context,
        options: CreateAgentOptions,
    ) -> BoxFuture<'static, Result<Arc<dyn Agent>, AgentError>> {
        let root = root.clone();
        Box::pin(async move {
            let agent_ctx =
                root.fork_scoped(ScopeKey::new(format!("agent:{}", options.session_id)));
            let session = options
                .session
                .clone()
                .unwrap_or_else(|| Session::new(options.session_id.clone()));
            // turn 号从会话日志续接：驱动器实例的生命周期不等于会话的生命周期。
            let last_turn = session.last_turn();
            let core = Arc::new(AgentCore {
                id: options.session_id.clone(),
                options: options.options.clone(),
                session,
                inbox: Inbox::new(),
                agent_ctx,
                root,
                adapter: options.adapter.clone(),
                phase: Arc::new(Mutex::new(Phase::Idle { last_turn })),
                gate: Arc::new(IdleGate::default()),
            });
            Ok(Arc::new(LoopAgent { core }) as Arc<dyn Agent>)
        })
    }
}
