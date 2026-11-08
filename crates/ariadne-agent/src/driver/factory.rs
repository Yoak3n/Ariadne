//! 驱动工厂：注册 `ariadne-loop` 并实现 `AgentFactory`。
//!
//! 单独一个文件的原因：这里有 `agent_factory!` 的静态注册与链接锚点，
//! 属于**装配面**而不是驱动状态机本体（那在 `core` / `turn`）。

use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use cos::agent::{Agent, AgentError, AgentFactory, CreateAgentOptions, Inbox};
use cos::core::{Context, ScopeKey};
use cos::session::Session;
use futures::future::BoxFuture;

use super::agent::LoopAgent;
use super::core::{AgentCore, IdleGate, Phase};
use super::nudge::WriteNudge;
use super::resume::ResumeTurn;
use super::signal::RunSignal;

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
    let _ =
        build_ariadne_loop as fn(&serde_json::Value) -> Result<Arc<dyn AgentFactory>, AgentError>;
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
            // 回合取消通道：AgentCore 持发送端（复位/置位），
            // 工具经 `ctx.get::<RunSignal>()` 拿接收端做协作式收束。
            let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
            agent_ctx
                .provide(RunSignal::from_receiver(cancel_rx))
                .map_err(|error| {
                    AgentError::Other(format!(
                        "注册回合取消信号失败（同一 root 只能有一个 agent；见 ADR-0009）: {error}"
                    ))
                })?;
            // 落笔提醒策略是 root 级服务（装配方按线决定挂不挂）。
            let write_nudge = agent_ctx.get::<WriteNudge>().ok().map(|nudge| *nudge);
            // 续跑请求同样是 root 级服务：装配方置位，驱动器消费一次。
            let resume = agent_ctx
                .get::<ResumeTurn>()
                .ok()
                .map(|flag| (*flag).clone())
                .unwrap_or_default();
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
                cancel_tx,
                write_nudge,
                resume,
                tool_only_steps: AtomicU32::new(0),
            });
            Ok(Arc::new(LoopAgent { core }) as Arc<dyn Agent>)
        })
    }
}
