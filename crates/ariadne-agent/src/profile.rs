//! Agent 画像：把「提示词段 + 工具集 + 模型选项」组装成不同能力的 agent。
//!
//! cos 的模型是「一个 root 一套工具；提示词段是 root 级服务」。所以
//! **一个画像 = 一个独立装配的 root**，能力互不污染。想要「同一进程多个 agent」，
//! 就装配多个 root，而不是在一个 root 里换工具面。
//!
//! 装配 root 的事在编排层（`ariadne-pipeline::assemble::assemble_agent`：cos 装配 → [`create`] 建 agent）；
//! 本模块只给画像与 [`create`]；驱动器测试用的独立 root 装配见 `#[cfg(test)] assemble`。

use std::sync::Arc;

use cos::agent::{Agent, AgentOptions, AgentRegistry, CreateAgentOptions};
use cos::llm::LlmAdapter;
use cos::session::Session;
use cos::system_prompt::{PromptSection, PromptSections};
use cos::tools::{Tool, ToolRegistry};

/// 一个 agent 的声明式画像。
pub struct AgentProfile {
    /// 角色标签（注入 `ToolRun.caller.role`，供工具层审计 / 门槛）。
    pub role: String,
    /// 会话 id。
    pub session_id: String,
    /// 系统提示词段（按序）。
    pub sections: Vec<PromptSection>,
    /// 该 agent 可用的工具。
    pub tools: Vec<Arc<dyn Tool>>,
    /// 模型 / 生成选项。
    pub options: AgentOptions,
}

impl AgentProfile {
    /// 新建画像。
    pub fn new(role: impl Into<String>, session_id: impl Into<String>) -> Self {
        let role = role.into();
        Self {
            options: AgentOptions {
                role: Some(role.clone()),
                ..Default::default()
            },
            role,
            session_id: session_id.into(),
            sections: Vec::new(),
            tools: Vec::new(),
        }
    }

    /// 加一段提示词。
    ///
    /// 段自带显式 `order`（cos `PromptSection`），装配时按它排序；名/序重复或空段
    /// 会在 [`create`] 被拒——段序不靠「谁先调 `section`」。
    pub fn section(mut self, section: PromptSection) -> Self {
        self.sections.push(section);
        self
    }

    /// 加一个工具。
    pub fn tool(mut self, tool: Arc<dyn Tool>) -> Self {
        self.tools.push(tool);
        self
    }

    /// 指定模型。
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.options.model = Some(model.into());
        self
    }

    /// 指定 provider。
    pub fn provider(mut self, provider: impl Into<String>) -> Self {
        self.options.provider = Some(provider.into());
        self
    }
}

/// 把画像落到一个**已装配**的根上下文上，创建 agent。
///
/// - 工具注册进该 root 的 `ToolRegistry`；
/// - 提示词段整体替换（覆盖 cos 装配时的缺省 persona；段序按 `order` 排，非法段拒收）；
/// - `session` 为 `None` 时新建空会话；传入既有会话即从日志续跑。
pub async fn create(
    root: &cos::core::Context,
    profile: &AgentProfile,
    adapter: Arc<dyn LlmAdapter>,
    session: Option<Session>,
) -> Result<Arc<dyn Agent>, String> {
    // 同轮续跑标志是 root 级服务：工厂建 agent 时读取，装配方（chat 线）置位。
    // 所有装配路径都经过这里，所以在这里兜底注册；已注册（测试预置）就不重复。
    if root.get::<crate::driver::ResumeTurn>().is_err() {
        root.provide(crate::driver::ResumeTurn::default())
            .map_err(|error| format!("注册续跑服务失败：{error}"))?;
    }
    {
        let registry = root
            .get::<ToolRegistry>()
            .map_err(|error| format!("tools 服务缺失：{error}"))?;
        for tool in &profile.tools {
            registry
                .register(tool.clone())
                .map_err(|error| format!("注册工具 {} 失败：{error}", tool.name()))?;
        }
    }
    root.get::<PromptSections>()
        .map_err(|error| format!("system-prompt 服务缺失：{error}"))?
        .replace(profile.sections.clone())
        .map_err(|error| format!("提示词段被拒：{error}"))?;
    let agents = root
        .get::<AgentRegistry>()
        .map_err(|error| format!("agents 服务缺失：{error}"))?
        .clone();
    agents
        .create(CreateAgentOptions {
            session,
            session_id: profile.session_id.clone(),
            options: profile.options.clone(),
            adapter,
        })
        .await
        .map_err(|error| format!("创建 agent 失败：{error}"))
}

/// **测试专用**：装配一个独立 root（零插件，驱动固定为 `ariadne-loop`）并按画像建 agent。
///
/// 生产装配在 `ariadne-pipeline::assemble::assemble_agent`（本 crate 是它的下层，不能反向
/// 依赖它），所以这段只服务本 crate 的驱动器测试——不编进运行时。
///
/// 返回 `(Assembled, agent)`：`Assembled` 需要保留（`finish_with` 收尾要用）。
#[cfg(test)]
pub async fn assemble(
    profile: &AgentProfile,
    adapter: Arc<dyn LlmAdapter>,
    session_path: Option<String>,
) -> Result<(cos::Assembled, Arc<dyn Agent>), String> {
    // 链接锚点：保证 ariadne-loop 的 inventory 注册表在（否则 assemble 里 set_driver 会失败）。
    let driver = crate::anchor();
    let config = cos::RunConfig {
        config_path: None,
        session_id: profile.session_id.clone(),
        session_path,
        agent_driver: Some(driver.to_string()),
        ..Default::default()
    };
    let app = cos::assemble(&config)
        .await
        .map_err(|error| format!("装配失败：{error}"))?;
    let agent = create(&app.root, profile, adapter, None).await?;
    Ok((app, agent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn ariadne_loop_driver_is_registered() {
        let _ = crate::anchor();
        let result = cos::assemble(&cos::RunConfig {
            config_path: None,
            session_id: "ariadne-loop-probe".into(),
            agent_driver: Some("ariadne-loop".into()),
            ..Default::default()
        })
        .await;
        assert!(
            result.is_ok(),
            "ariadne-loop 驱动未被链接进注册表：{:?}",
            result.err()
        );
    }

    #[test]
    fn profile_builder_sets_role_and_tools() {
        let profile = AgentProfile::new("crawler", "crawl-1")
            .section(PromptSection::new("persona", 10, "你是网络检索助手"))
            .model("m-test");
        assert_eq!(profile.role, "crawler");
        assert_eq!(profile.options.role.as_deref(), Some("crawler"));
        assert_eq!(profile.options.model.as_deref(), Some("m-test"));
        assert_eq!(profile.sections.len(), 1);
        assert_eq!(profile.sections[0].order, 10);
    }
}
