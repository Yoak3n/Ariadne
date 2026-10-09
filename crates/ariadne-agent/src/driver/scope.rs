//! 子 agent 的 scope 父子接线（handoff §5.8 ★：把 cos scope 路由用起来）。
//!
//! cos 的 Registry 在 fork 之间共享，所以「一画像一独立 root」（[`crate::profile`]）是
//! 工具面 / 提示词隔离的唯一手段——也因此父对子的**事件介入**只能借住在子的 root 里：
//!
//! 1. 在子 root 的 registry 绑 `bind_scope_parent("agent:<child>", "agent:<parent>")`
//!    （每个 key 只允许绑一次；之后子的驱动分发 `target = Key("agent:<child>")` 时，
//!    路由链 = `[child, parent]`）；
//! 2. 经 `child_root.fork_scoped("agent:<parent>")` 注册父 tag 监听器——父监听器住在
//!    子的 registry 里、tag 是父 key，于是被 admit；父由此经上游 waterfall 介入子。
//!
//! 「子之间互不感知」不需要额外机制：每个装配 root 各有一份 Registry，A 的介入面
//! 物理上不在 B 的 registry 里。
//!
//! [`ParentScope`] 就是这个介入面的载体：**drop 即自动卸载**（cos Fiber 的逆序回滚），
//! 所以「父的介入面」寿命 = 子的活跃期；领域层拿住它直到子跑完。

use std::sync::Arc;

use cos::agent::{PreStepDecision, PreStepPayload};
use cos::core::{Context, CoreError, ScopeKey};
use cos::llm::LlmRequest;
use cos::tools::{PreDecision, ToolRun};

/// agent 的 scope key 形状（与驱动器 emit 的 `agent:<id>` 同一来源，勿改）。
fn agent_key(agent_id: &str) -> ScopeKey {
    ScopeKey::new(format!("agent:{agent_id}"))
}

/// 父对子的介入面（waterfall 监听器 + 父子链绑定）。
///
/// 上游三拦截点（handoff §5.8 口径）：`agent/pre-step`（可拒收 step）、
/// `agent/request`（可替换整请求，含 system）、`tools/pre-execute`（可 Deny）。
pub struct ParentScope {
    /// 介入面载体：注册处 ctx。持有它监听器才活着；drop 即失效。
    ctx: Context,
}

impl ParentScope {
    /// 在子 agent 的装配根上接线：绑父子链 + 建父 tag 介入面。
    ///
    /// 必须在子第一次跑 turn 之前调用；对同一 `(child, parent)` 重复绑会报错
    /// （cos：每个 key 只允许绑定一次）。
    pub fn bind(
        child_root: &Context,
        child_agent_id: &str,
        parent_agent_id: &str,
    ) -> Result<Self, String> {
        child_root
            .bind_scope_parent(agent_key(child_agent_id), agent_key(parent_agent_id))
            .map_err(|error| {
                format!(
                    "scope 父子链绑定失败（child {child_agent_id} → parent {parent_agent_id}）: {error}"
                )
            })?;
        Ok(Self {
            ctx: child_root.fork_scoped(agent_key(parent_agent_id)),
        })
    }

    /// `agent/pre-step` 介入：`policy.some(v)` 直接以 `v` 收束链（如拒收 step / 换消息），
    /// `None` 透传到链尾默认（enter 原消息）。
    pub fn on_pre_step<F>(&self, policy: F) -> Result<(), CoreError>
    where
        F: Fn(&PreStepPayload) -> Option<PreStepDecision> + Send + Sync + 'static,
    {
        let policy = Arc::new(policy);
        self.ctx
            .on_waterfall::<PreStepPayload, PreStepDecision>("agent/pre-step", move |d| {
                let policy = Arc::clone(&policy);
                Box::pin(async move {
                    match policy(d.value()) {
                        Some(decision) => decision,
                        None => d.next().await,
                    }
                })
            })
            .map(|_| ())
    }

    /// `agent/request` 介入：`policy.some(req)` 整请求替换（如往 system 注收敛指令），
    /// `None` 透传。
    pub fn on_request<F>(&self, policy: F) -> Result<(), CoreError>
    where
        F: Fn(&LlmRequest) -> Option<LlmRequest> + Send + Sync + 'static,
    {
        let policy = Arc::new(policy);
        self.ctx
            .on_waterfall::<LlmRequest, LlmRequest>("agent/request", move |d| {
                let policy = Arc::clone(&policy);
                Box::pin(async move {
                    match policy(d.value()) {
                        Some(request) => {
                            d.set_value(request);
                            d.next().await
                        }
                        None => d.next().await,
                    }
                })
            })
            .map(|_| ())
    }

    /// `tools/pre-execute` 介入：`policy.some(v)` 以 `v` 收束（`Deny` = 拒绝该次工具调用），
    /// `None` 透传。分发 regardless of scope（cos 管线用 `All` 目标），但注册时仍打父 tag
    /// ——与另两个拦截点同一拥有者。
    pub fn on_pre_execute<F>(&self, policy: F) -> Result<(), CoreError>
    where
        F: Fn(&ToolRun) -> Option<PreDecision> + Send + Sync + 'static,
    {
        let policy = Arc::new(policy);
        self.ctx
            .on_waterfall::<ToolRun, PreDecision>("tools/pre-execute", move |d| {
                let policy = Arc::clone(&policy);
                Box::pin(async move {
                    match policy(d.value()) {
                        Some(decision) => decision,
                        None => d.next().await,
                    }
                })
            })
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use cos::core::{CoreError, EventPayload, ScopeTarget};

    use super::*;

    /// 自灭计数载荷（事件值可以是任意 `Arc<dyn Any + Send + Sync>`）。
    type Counter = Arc<AtomicUsize>;

    /// 父 tag 监听器收到子的 Key 分发（事件只向上流）。
    #[test]
    fn parent_tagged_listener_receives_child_dispatch() {
        let root = Context::root();
        let face = ParentScope::bind(&root, "child-1", "parent").unwrap();
        let hits: Counter = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        // 经介入面（face 自身持有的 ctx，fiber 存活）注册的监听器打的是父 tag。
        face.ctx
            .on("evt", move |_: &EventPayload| {
                h.fetch_add(1, Ordering::SeqCst);
            })
            .unwrap();

        root.target(ScopeTarget::Key(agent_key("child-1")))
            .emit("evt", hits.clone() as EventPayload);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    /// 兄例子互不感知：A 的介入面不在 B 的 registry 里（各自独立 root）。
    #[test]
    fn siblings_do_not_see_each_other() {
        let root_a = Context::root();
        let root_b = Context::root();
        let face = ParentScope::bind(&root_a, "child-a", "parent").unwrap();
        let hits: Counter = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        face.ctx
            .fork()
            .on("evt", move |_: &EventPayload| {
                h.fetch_add(1, Ordering::SeqCst);
            })
            .unwrap();

        // 在 B 的 root 上分发（target = 同名 key）也不会触达 A 里的监听器。
        root_b
            .target(ScopeTarget::Key(agent_key("child-b")))
            .emit("evt", hits.clone() as EventPayload);
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }

    /// 同一 (child, parent) 的父子链只允许绑一次。
    #[test]
    fn repeated_bind_is_rejected() {
        let root = Context::root();
        ParentScope::bind(&root, "child-1", "parent").unwrap();
        let second = ParentScope::bind(&root, "child-1", "parent");
        assert!(second.is_err(), "重复绑同一父子链应报错");
        assert!(second.err().unwrap().contains("scope 父子链绑定失败"));
    }

    /// 父子链拒绝成环：child 已挂在 parent 之下时，把 parent 挂到 child 下会被拒。
    #[test]
    fn cycle_is_rejected() {
        let root = Context::root();
        root.bind_scope_parent(agent_key("child"), agent_key("parent"))
            .unwrap();
        let error = root
            .bind_scope_parent(agent_key("parent"), agent_key("child"))
            .unwrap_err();
        assert!(matches!(error, CoreError::ScopeParentCycle(_, _)));
    }

    /// waterfall 介入：policy 拒收直达，否则透传到链尾默认。
    #[tokio::test]
    async fn pre_step_policy_short_circuits_or_delegates() {
        let root = Context::root();
        let face = ParentScope::bind(&root, "child-1", "parent").unwrap();
        face.on_pre_step(|payload: &PreStepPayload| {
            if payload.step > 1 {
                Some(PreStepDecision::Reject)
            } else {
                None
            }
        })
        .unwrap();

        let payload = PreStepPayload {
            agent_id: "child-1".into(),
            messages: Vec::new(),
            turn: 1,
            step: 2,
        };
        let blocked = root
            .target(ScopeTarget::Key(agent_key("child-1")))
            .waterfall("agent/pre-step", payload.clone(), |d| {
                Box::pin(async move {
                    PreStepDecision::Enter {
                        messages: d.value().messages.clone(),
                    }
                })
            })
            .await
            .unwrap();
        assert!(
            matches!(blocked, PreStepDecision::Reject),
            "step>1 应被父拒收"
        );

        let allowed = root
            .target(ScopeTarget::Key(agent_key("child-1")))
            .waterfall(
                "agent/pre-step",
                PreStepPayload {
                    agent_id: "child-1".into(),
                    messages: Vec::new(),
                    turn: 1,
                    step: 1,
                },
                |d| {
                    Box::pin(async move {
                        PreStepDecision::Enter {
                            messages: d.value().messages.clone(),
                        }
                    })
                },
            )
            .await
            .unwrap();
        assert!(
            matches!(allowed, PreStepDecision::Enter { .. }),
            "step≤1 应透传到默认 enter"
        );
    }
}
