//! **统一装配的实现**：三条线（生成 / 交流 / 检查）曾经各写一遍的这段编排收敛到这里。
//!
//! 收敛掉的是**重复的接线**，不是各线的语义：
//! 1. `anchor()` + `RunConfig`（零插件 + Ariadne 自有驱动 `ariadne-loop`）；
//! 2. `assemble()`；
//! 3. 工具注册（领域工具面按线取子集）；
//! 4. `AgentProfile` → `profile::create()` 建 agent（角色 / 模型 / 提示词段）。
//!
//! 收尾（`finish_with`）不在本模块：它要求 agent 与本轮 config 同时在场，
//! 而 config 的所有权随装配走的，硬塞进来只会把生命周期绕回去。
//!
//! 对外入口仍是 `crate::assemble::assemble_agent`（经 `agent/mod.rs` re-export），
//! 所以本文件只是把实现从 `mod.rs` 搬出来，调用方一行都不用改。

use std::sync::Arc;

use ariadne_agent::domain::{
    CardStore, EvidenceStore, FetchSourceTool, MarkPendingTool, MarkTermTool, PendingStore,
    TermStore, ViewTreeTool, WriteCardTool,
};
use ariadne_agent::driver::WriteNudge;
use ariadne_agent::profile::{self, AgentProfile};
use ariadne_agent::toolbox::Toolbox;
use ariadne_agent::tools::fs::Workspace;
use ariadne_agent::tools::shell::{ApprovalContext, RunCommandTool};
use ariadne_agent::tools::web::search::{SearchConfig, SearchTool};
use ariadne_agent::tools::web::{CrawlTool, FetchUrlTool, Renderer, WebClient};
use cos::agent::Agent;
use cos::llm::LlmAdapter;
use cos::system_prompt::PromptSection;
use cos::{assemble, Assembled as CosAssembled, RunConfig, Session};

use crate::assemble::view::PanoramaView;
use crate::db::Snapshot;
use crate::prompts;

/// 一条线的 agent 装配请求。
///
/// `sections` 是**本线的提示词段**（core + 角色 + 本轮注入），由调用方按线给全——
/// 装配层不理解"哪些段属于哪条线"这种领域语义。
pub struct AgentSetup {
    /// 会话 id（三条线各自不同：`gen-` / `chat-` / `check-`）。
    pub session_id: String,
    /// 会话事实源路径（`None` = 不落 cos 会话文件，如检查线自足）。
    pub session_path: Option<String>,
    /// 既有会话（交流线跨轮续跑用；`None` = 新建空会话）。
    pub session: Option<Session>,
    /// 角色标签（进 `ToolRun.caller.role`，工具层据此审计 / 门槛）。
    pub role: String,
    /// 本线的提示词段（自带显式段序；装配前经 [`crate::prompts::validate_line`] 校验）。
    pub sections: Vec<PromptSection>,
    /// 本线的工具面。
    pub tools: AgentTools,
    /// 模型名。
    pub model: String,
    /// 单轮 token 上限。
    pub max_tokens: u32,
    /// 落笔提醒（`None` = 不提醒）。主线教学轮用它把「只查资料不动笔」拉回来；
    /// 研究线批量建图不该被它打断。
    pub write_nudge: Option<WriteNudge>,
    /// LLM 适配器。
    pub adapter: Arc<dyn LlmAdapter>,
}

/// 本线的工具面：仓储在这里创建，调用方拿走去落库。
///
/// 工具只做校验与收集，**落库由调用方在一轮结束后 flush**——
/// 这是三条线共同的授权切面，也是本结构特意把仓储暴露出去的原因。
pub struct AgentTools {
    /// 卡片仓储（生成线 / 交流线用）。
    pub cards: Arc<CardStore>,
    /// 待补仓储（交流线用）。
    pub pending: Arc<PendingStore>,
    /// 术语仓储（交流线用）。
    pub terms: Arc<TermStore>,
    /// 抓取台账（生成线用：来源落库时从中盖 `content_hash` / `snippet`）。
    pub evidence: Arc<EvidenceStore>,
    /// 本线要注册的工具。
    tools: Vec<Arc<dyn cos::tools::Tool>>,
}

impl AgentTools {
    /// 不开放任何领域工具（纯对话 / 判定线之外的场景）。
    pub fn none() -> Self {
        Self {
            cards: Arc::new(CardStore::new()),
            pending: Arc::new(PendingStore::new()),
            terms: Arc::new(TermStore::new()),
            evidence: Arc::new(EvidenceStore::new()),
            tools: Vec::new(),
        }
    }

    /// 线①（生成 / 研究）工具面：落卡 + **真检索** + 批量抓取 + 工作区文件。
    ///
    /// - `fs_root`：fs 工具的根（有课程目录时是课程目录；否则与研究笔记根相同）；
    /// - `workspace_root`：研究笔记的落盘根（`sources/` 的父目录，目录由调用方先建）；
    /// - `search`：检索后端设置；**`None` = 不挂 `web_search`**——没配置就是没这个能力，
    ///   而不是挂一个永远报错的工具（「动作可用性收窄」，见 `docs/research-agents.md` 3.1）；
    /// - `renderer`：无头浏览器渲染器；**`None` = 纯 HTTP 抓取**（`[browser]` 表未配置）。
    ///   配了则 `fetch_source` / `crawl` 先经真实浏览器渲染（JS 页面可读、懒加载触发），
    ///   fan-out 场景里父与子共享同一个实例（一次 run 一个浏览器进程）；
    /// - `evidence`：抓取台账（由调用方注入——fan-out 场景里父与编排层共享同一个台账，
    ///   子探测的抓取经编排层回收后并进它，flush 才能盖到 `source` 表）；
    /// - `fetch_source` / `crawl` / `web_search` 共用同一个 [`Toolbox`] 的 HTTP 客户端
    ///   （同一连接池）；`crawl` 只批量取材**不进台账**，引用前仍须逐条 `fetch_source`。
    pub fn research(
        fs_root: impl Into<std::path::PathBuf>,
        workspace_root: impl Into<std::path::PathBuf>,
        search: Option<SearchConfig>,
        renderer: Option<Renderer>,
        evidence: Arc<EvidenceStore>,
    ) -> Self {
        let cards = Arc::new(CardStore::new());
        let fs: std::path::PathBuf = fs_root.into();
        let ws: std::path::PathBuf = workspace_root.into();
        let sources = ws.join("sources");
        let web = WebClient::new().with_renderer(renderer);
        let toolbox = Toolbox::with_web(Workspace::new(fs), web);
        let mut tools: Vec<Arc<dyn cos::tools::Tool>> = vec![
            Arc::new(WriteCardTool::new(cards.clone())),
            Arc::new(FetchSourceTool::new(
                toolbox.web_client().clone(),
                evidence.clone(),
                Some(sources),
            )),
            Arc::new(CrawlTool::new(toolbox.web_client().clone())),
        ];
        if let Some(config) = search {
            tools.push(Arc::new(SearchTool::new(
                toolbox.web_client().clone(),
                config,
            )));
        }
        // 工作区文件：研究笔记落盘（长任务的上下文靠「落盘 + 按需回读」，不靠摘要）
        tools.extend(toolbox.fs());
        Self {
            cards,
            pending: Arc::new(PendingStore::new()),
            terms: Arc::new(TermStore::new()),
            evidence,
            tools,
        }
    }

    /// 线① 的**只读探测**子工具面（fan-out 子 agent，见 `research/fanout.rs`）：
    /// 真检索 + 批量抓取 + 工作区文件，**不挂 `write_card`**——子 agent 口径是
    /// 「只答问题、只取材」（`docs/research/04` §2.2），产卡由父 agent 汇总。
    ///
    /// 子用**自己的**台账（独立可数、可按子拆解）；编排层回收结束时把每子的台账
    /// 并进父台账（`spawn_research` 的回收路径）。渲染器与父共享（一次 run 一个进程）。
    pub fn probe(
        fs_root: impl Into<std::path::PathBuf>,
        workspace_root: impl Into<std::path::PathBuf>,
        search: Option<SearchConfig>,
        renderer: Option<Renderer>,
    ) -> Self {
        let evidence = Arc::new(EvidenceStore::new());
        let fs: std::path::PathBuf = fs_root.into();
        let ws: std::path::PathBuf = workspace_root.into();
        let sources = ws.join("sources");
        let web = WebClient::new().with_renderer(renderer);
        let toolbox = Toolbox::with_web(Workspace::new(fs), web);
        let mut tools: Vec<Arc<dyn cos::tools::Tool>> = vec![
            Arc::new(FetchSourceTool::new(
                toolbox.web_client().clone(),
                evidence.clone(),
                Some(sources),
            )),
            Arc::new(CrawlTool::new(toolbox.web_client().clone())),
        ];
        if let Some(config) = search {
            tools.push(Arc::new(SearchTool::new(
                toolbox.web_client().clone(),
                config,
            )));
        }
        tools.extend(toolbox.fs());
        Self {
            cards: Arc::new(CardStore::new()),
            pending: Arc::new(PendingStore::new()),
            terms: Arc::new(TermStore::new()),
            evidence,
            tools,
        }
    }

    /// 交流线工具面：下钻 + 落卡 + 待补 + 术语 + **联网 + 课程目录能力**。
    ///
    /// `snapshot` 给 `view_tree` 用；没有快照就不挂该工具（而不是挂一个永远报错的）。
    /// 联网工具（`fetch_url` / `crawl`，配了检索后端再加 `web_search`）总是挂；
    /// `workspace` 有值时才挂文件工具（课程目录或研究资料工作区），
    /// `approval` 有值时再挂 `run_command`，危险命令先过审批表。
    pub fn companion(
        snapshot: Option<Arc<Snapshot>>,
        workspace: Option<Workspace>,
        search: Option<SearchConfig>,
        renderer: Option<Renderer>,
        approval: Option<ApprovalContext>,
    ) -> Self {
        let cards = Arc::new(CardStore::new());
        let pending = Arc::new(PendingStore::new());
        let terms = Arc::new(TermStore::new());
        let mut tools: Vec<Arc<dyn cos::tools::Tool>> =
            vec![Arc::new(WriteCardTool::new(cards.clone()))];
        if let Some(snap) = snapshot {
            // 全景图：快照（存量）+ 本轮内存增量（这轮已收集的修改）——
            // agent 改完沉淀能立刻整体复看（见 view::PanoramaView）。
            tools.push(Arc::new(ViewTreeTool::new(Arc::new(PanoramaView::new(
                (*snap).clone(),
                cards.clone(),
                pending.clone(),
            )))));
        }
        tools.push(Arc::new(MarkPendingTool::new(pending.clone())));
        tools.push(Arc::new(MarkTermTool::new(terms.clone())));
        // 联网不需要工作区：讲课时随时可以查资料。
        let web = WebClient::new().with_renderer(renderer);
        tools.push(Arc::new(FetchUrlTool::new(web.clone())));
        tools.push(Arc::new(CrawlTool::new(web.clone())));
        if let Some(config) = search {
            tools.push(Arc::new(SearchTool::new(web.clone(), config)));
        }
        if let Some(ws) = workspace {
            let toolbox = Toolbox::with_web(ws.clone(), web);
            tools.extend(toolbox.fs());
            if let Some(approval) = approval {
                tools.push(Arc::new(RunCommandTool::new(
                    ws,
                    approval.policy,
                    approval.broker,
                    approval.sink,
                )));
            }
        }
        Self {
            cards,
            pending,
            terms,
            evidence: Arc::new(EvidenceStore::new()),
            tools,
        }
    }

    /// 额外挂一个本轮专用的工具（如检查线的 `submit_verdict`，仓储由调用方持有）。
    pub fn with(mut self, tool: Arc<dyn cos::tools::Tool>) -> Self {
        self.tools.push(tool);
        self
    }

    /// 复用同一套仓储与工具句柄（阶段拆分：一阶段一个 agent，工具面共享）。
    ///
    /// 工具是 `Arc<dyn Tool>`，克隆只增加引用计数；仓储同样共享——阶段之间靠
    /// 落库产物交接，工具里收集的东西（卡片 / 证据 / 计划 / 规格）必须还是同一份。
    pub fn shared(&self) -> Self {
        Self {
            cards: self.cards.clone(),
            pending: self.pending.clone(),
            terms: self.terms.clone(),
            evidence: self.evidence.clone(),
            tools: self.tools.clone(),
        }
    }

    /// 只保留本阶段允许的领域工具（通用文件 / 网络工具全部保留）。
    ///
    /// `DOMAIN_TOOL_NAMES` 是领域工具的**唯一清单**：新增领域工具必须登记，
    /// 否则会被当成通用工具放行到所有阶段（构建阶段又会出现落卡/计划工具）。
    pub fn domain_only(&self, allowed: &[&str]) -> Self {
        let mut out = self.shared();
        out.tools.retain(|tool| {
            let name = tool.name();
            !DOMAIN_TOOL_NAMES.contains(&name) || allowed.contains(&name)
        });
        out
    }
}

/// 领域工具名清单（按阶段收窄的依据；修订工具不挂阶段，但也要被视作领域工具）。
const DOMAIN_TOOL_NAMES: [&str; 9] = [
    "write_card",
    "submit_plan",
    "close_step",
    "submit_course_title",
    "submit_chapter_spec",
    "spawn_research",
    "submit_graph",
    "finish_graph",
    "submit_course_revision",
];

/// 装配结果：根上下文（收尾要用）+ agent + 本轮 config。
pub struct Assembled {
    /// cos 装配根（`finish_with` 需要）。
    pub app: CosAssembled,
    /// 本轮 config（`finish_with` 需要）。
    pub config: RunConfig,
    /// 建好的 agent。
    pub agent: Arc<dyn Agent>,
}

impl Assembled {
    /// 收尾：不变量检查 + 会话落盘 + 重放校验。
    ///
    /// 三条线的收尾动作完全一致，所以放在这里；调用方不必知道
    /// `finish_with` 要哪三样东西（也不该知道）。
    pub async fn finish(&self) -> Result<cos::RunReport, String> {
        cos::finish_with(&self.app, &self.agent, &self.config)
            .await
            .map_err(|e| format!("收尾失败: {e}"))
    }
}

/// 按线装配一个 agent：锚点 → 零插件装配 → 注册工具 → 按画像创建。
pub async fn assemble_agent(setup: AgentSetup) -> Result<(Assembled, AgentTools), String> {
    // 先取出工具面（下面的字段要逐个 move 进 config / 画像）
    let AgentSetup {
        session_id,
        session_path,
        session,
        role,
        sections,
        tools,
        model,
        max_tokens,
        write_nudge,
        adapter,
        ..
    } = setup;

    // 1. 链接锚点：保证 ariadne-loop 的 inventory 注册表在（否则 set_driver 会失败）
    let _ = ariadne_agent::anchor();
    let config = RunConfig {
        config_path: None,
        dump_config: false,
        session_id: session_id.clone(),
        prompt: None,
        session_path,
        cancel: None,
        llm: None,
        agent_llm: None,
        agent_driver: Some(ariadne_agent::ARIADNE_LOOP_DRIVER_ID.to_string()),
        patch_files: Vec::new(),
    };
    let app = assemble(&config)
        .await
        .map_err(|e| format!("装配失败: {e}"))?;

    // 落笔提醒是 root 级服务：驱动器建 agent 时读取，三条线按需挂。
    if let Some(nudge) = write_nudge {
        app.root
            .provide(nudge)
            .map_err(|e| format!("注册落笔提醒失败: {e}"))?;
    }

    // 2. 按画像组装（工具 + 提示词段 + 角色 + 模型）并创建 agent
    //    段集合先自检：空段 / 丢纪律段（core 不在最小段序）/ 重段名重段序都在这里炸，
    //    不会静默装配出一个 system 不含纪律的 agent（cos 的 replace 还会再查一遍）。
    prompts::validate_line(&sections)?;
    let mut agent_profile = AgentProfile::new(role, session_id).model(model.clone());
    agent_profile.options.max_tokens = Some(max_tokens);
    for section in sections {
        agent_profile = agent_profile.section(section);
    }
    for tool in &tools.tools {
        agent_profile = agent_profile.tool(tool.clone());
    }
    let agent = profile::create(&app.root, &agent_profile, adapter, session)
        .await
        .map_err(|e| format!("创建 agent 失败：{e}"))?;

    Ok((Assembled { app, config, agent }, tools))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tools: &[Arc<dyn cos::tools::Tool>]) -> Vec<&'static str> {
        tools.iter().map(|t| t.name()).collect()
    }

    /// 工具面接线防漂移：crawl 挂进两线；probe 不产卡；未配置检索后端就没有 `web_search`。
    #[test]
    fn research_and_probe_faces_wire_crawl() {
        let research = AgentTools::research(
            "/tmp/ariadne-ws",
            "/tmp/ariadne-ws",
            None,
            None,
            Arc::new(EvidenceStore::new()),
        );
        let r = names(&research.tools);
        assert!(r.contains(&"fetch_source") && r.contains(&"crawl") && r.contains(&"write_card"));
        assert!(!r.contains(&"web_search"));

        let probe = AgentTools::probe("/tmp/ariadne-ws", "/tmp/ariadne-ws", None, None);
        let p = names(&probe.tools);
        assert!(p.contains(&"fetch_source") && p.contains(&"crawl"));
        assert!(!p.contains(&"write_card") && !p.contains(&"web_search"));
    }

    /// 交流线：没有工作区时只有领域工具；有工作区才挂文件/联网/命令。
    #[test]
    fn companion_face_adds_course_tools_only_with_a_workspace() {
        let plain = AgentTools::companion(None, None, None, None, None);
        let plain_names = names(&plain.tools);
        assert!(plain_names.contains(&"write_card"));
        assert!(plain_names.contains(&"mark_term"));
        assert!(plain_names.contains(&"fetch_url"), "联网不需要工作区");
        assert!(plain_names.contains(&"crawl"));
        assert!(!plain_names.contains(&"read_file"));
        assert!(!plain_names.contains(&"run_command"));

        let approval = Some(ApprovalContext {
            broker: Arc::new(ariadne_agent::tools::shell::ApprovalBroker::new()),
            sink: None,
            policy: ariadne_agent::tools::shell::ShellPolicy::default(),
        });
        let full = AgentTools::companion(
            None,
            Some(Workspace::new_free("/tmp/ariadne-ws")),
            None,
            None,
            approval,
        );
        let full_names = names(&full.tools);
        for tool in [
            "read_file",
            "write_file",
            "search_text",
            "list_dir",
            "glob",
            "fetch_url",
            "crawl",
            "run_command",
        ] {
            assert!(full_names.contains(&tool), "{tool} 应挂上：{full_names:?}");
        }
        assert!(!full_names.contains(&"web_search"), "没配置检索后端就不挂");
    }
}
