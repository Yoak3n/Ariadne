//! 线① 主流程：装配 → （骨架 | 五阶段）→ 落库 → 收尾报告。
//!
//! 从 `cli/generate.rs` 搬到线① 领域模块：**CLI 只做参数适配，编排属于领域层**
//! （与 `chat/`、`check/` 同形）。阶段循环本身只认 [`STAGES`] 这张表。

use std::sync::Arc;

use cos::system_prompt::PromptSections;

use ariadne_agent::domain::EvidenceStore;

use super::build::{flush_cards_and_signals, handle_build};
use super::fanout::{ChildBudget, FanoutSetup, SpawnResearchTool, MAX_CONCURRENT};
use super::stages::{apply_sections, Sink, STAGES};
use super::turn::{run_stage_once, StageSink};
use crate::agent::{assemble_agent, AgentSetup, AgentTools};
use crate::calibration::Calibration;
use crate::db::{GraphInsert, StateDb};
use crate::llm::LlmSettings;
use crate::output::{emit, emit_note};
use crate::pipeline::PipelineEvent;
use crate::report::emit_report;

use cos::llm::LlmAdapter;
use cos::tools::Tool;

/// 线① 的一次运行参数（CLI 只负责把 clap 结构映射成它）。
pub struct Params {
    /// 领域名（如 Python）。
    pub domain: String,
    /// 真跑：接真实 LLM；缺省为骨架模式（只走事件流）。
    pub live: bool,
    /// 学习状态库路径（缺省 `runs/state-<domain>.db`）。
    pub db: Option<String>,
    /// 校准三参数。
    pub calibration: Calibration,
    /// LLM 设置来源（原样交给 [`LlmSettings::resolve`]）。
    pub llm: LlmArgs,
}

/// LLM 侧参数：key 只从参数或本地配置文件来，不走环境变量。
pub struct LlmArgs {
    /// 本地配置文件路径（缺省 `./ariadne.local.toml`）。
    pub config: Option<String>,
    /// API key。
    pub api_key: Option<String>,
    /// 端点。
    pub base_url: Option<String>,
    /// 模型。
    pub model: Option<String>,
}

/// 跑一次生成：装配 → （骨架 | 五阶段）→ 落库 → 报告。
pub async fn run(params: Params) -> Result<(), cos::AppError> {
    let Params {
        domain,
        live,
        db,
        calibration,
        llm,
    } = params;

    // 会话 JSONL = 事实源：落盘到 runs/（历史/投影分层的"历史"一侧）
    std::fs::create_dir_all("runs")
        .map_err(|e| cos::AppError::Other(format!("创建 runs/ 目录失败: {e}")))?;
    let session_path = format!("runs/session-{domain}.jsonl");

    emit_note(
        "assemble",
        format!("领域「{domain}」：校准三参数：{}", calibration.to_line()),
    );
    if !calibration.pending_fields().is_empty() {
        emit_note(
            "assemble",
            format!(
                "回填提醒：{:?} 仍是代填假设，可用 --purpose / --level / --budget 回填后复验",
                calibration.pending_fields()
            ),
        );
    }

    if !live {
        // 骨架模式：只跑结构化事件流，不碰 LLM 与状态库
        for spec in &STAGES {
            let id = spec.stage.id();
            emit(&PipelineEvent::StageStart { stage: id });
            emit_note(id, "骨架阶段：占位（--live 接真实 LLM）");
            emit(&PipelineEvent::StageEnd { stage: id });
        }
        return Ok(());
    }

    // 学习状态库（schema 投影：11 张表）
    let db_path = std::path::PathBuf::from(db.unwrap_or_else(|| format!("runs/state-{domain}.db")));
    let state_db = StateDb::open(&db_path).map_err(cos::AppError::Other)?;
    let domain_id = state_db
        .ensure_domain(&domain, &calibration.to_json())
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "学习状态库就绪：{}（domain {domain_id}）",
            db_path.display()
        ),
    );

    // 真跑：LLM 设置（key 来自参数或本地配置文件，不走环境变量）
    let settings = LlmSettings::resolve(llm.config.clone(), llm.api_key, llm.base_url, llm.model)
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "LLM 就绪：{} @ {}（key 已解析，不输出）",
            settings.model, settings.base_url
        ),
    );

    // 检索后端：没有 `[search]` 表就不挂 `web_search`——没配置就是没这个能力
    let search = crate::search::load(llm.config.as_deref()).map_err(cos::AppError::Other)?;
    let has_search = search.is_some();
    match &search {
        Some(config) => emit_note(
            "assemble",
            format!(
                "检索后端：{} @ {}（缺省 {} 条）",
                config.backend.id(),
                config.base_url,
                config.max_results
            ),
        ),
        None => emit_note(
            "assemble",
            "未配置检索后端：本轮不挂 web_search，检索阶段退回「标注待联网核验」口径\
             （在 ariadne.local.toml 写 [search] 表即可开启）",
        ),
    }

    // 研究笔记工作区：fs 工具的路径围栏（长任务的上下文靠「落盘 + 按需回读」）
    let workspace = format!("runs/research-{domain}");
    std::fs::create_dir_all(&workspace)
        .map_err(|e| cos::AppError::Other(format!("创建研究笔记工作区 {workspace} 失败: {e}")))?;

    // 统一装配：线① 工具面 = 落卡 + 抓取台账 + 检索（可选）+ 工作区文件
    //         + spawn_research（coverage 型子探测的受控派发，见 research/fanout.rs）。
    //
    // 台账**提前自建**：父的 fetch_source 与 fan-out 子探测共用同一个 EvidenceStore，
    // 子的抓取在回收时逐条并入——flush（handle_build / flush_cards_and_signals）才盖到 source 表。
    let adapter: Arc<dyn LlmAdapter> = Arc::new(settings.build_adapter());
    let evidence = Arc::new(EvidenceStore::new());
    let spawn_tool: Arc<dyn Tool> = Arc::new(SpawnResearchTool::new(FanoutSetup {
        domain: domain.clone(),
        parent_agent_id: format!("gen-{domain}"),
        workspace: workspace.clone().into(),
        search: search.clone(),
        evidence: evidence.clone(),
        adapter: adapter.clone(),
        model: settings.model.clone(),
        budget: ChildBudget::default(),
    }));
    let setup = AgentSetup {
        domain: domain.clone(),
        session_id: format!("gen-{domain}"),
        session_path: Some(session_path.clone()),
        session: None,
        role: "gen".into(),
        // 阶段提示词段在循环里逐阶段切换（见 stages::apply_sections）
        sections: Vec::new(),
        tools: AgentTools::research(workspace.clone(), search, evidence).with(spawn_tool),
        snapshot: None,
        model: settings.model.clone(),
        max_tokens: 16384,
        adapter,
    };
    let (assembled, tooling) = assemble_agent(setup).await.map_err(cos::AppError::Other)?;
    let agent = assembled.agent.clone();
    let store = tooling.cards.clone();
    let evidence = tooling.evidence.clone();
    emit_note(
        "assemble",
        format!(
            "零插件装配完成：落卡 / 抓取台账 / 工作区文件{}；子探测 spawn_research 可用（并发 ≤{MAX_CONCURRENT}）",
            if has_search {
                " / web_search"
            } else {
                "（无检索后端）"
            }
        ),
    );

    let sections = assembled.app.root.get::<PromptSections>().expect("刚装配");
    let mut graph_insert: Option<GraphInsert> = None;
    for spec in &STAGES {
        let stage = spec.stage;
        let id = stage.id();
        apply_sections(&sections, stage);
        emit(&PipelineEvent::StageStart { stage: id });

        let sink = StageSink {
            db: &state_db,
            domain_id: &domain_id,
            session_path: &session_path,
        };
        let outcome = run_stage_once(&agent, &sink, &domain, stage, &calibration).await;

        if spec.sink == Sink::Graph {
            let fetched = evidence.list();
            graph_insert = handle_build(
                &state_db,
                &domain_id,
                &outcome.reply,
                &session_path,
                &fetched,
            );
        }
        emit(&PipelineEvent::StageEnd { stage: id });
    }

    // 抓取门槛留痕：被拒的抓取（HTTP 失败 / 命中反爬页）逐条记行为信号——
    // 否则事后分不清「没抓到」与「压根没抓」（与落卡门槛同一条道理）。
    let fetch_rejections = evidence.rejections();
    for rejection in &fetch_rejections {
        let _ =
            state_db.record_signal(&domain_id, "check_error", Some("抓取门槛"), rejection, None);
    }
    if !fetch_rejections.is_empty() {
        emit_note(
            "assemble",
            format!(
                "抓取门槛留痕 {} 次（已逐条记为行为信号）",
                fetch_rejections.len()
            ),
        );
    }
    emit_note(
        "assemble",
        format!("本轮抓取台账 {} 条（可核验来源）", evidence.len()),
    );

    // 卡片落库 + 拒收留痕 + 用户标记信号
    flush_cards_and_signals(
        &state_db,
        &domain_id,
        &store,
        graph_insert.as_ref().map(|g| &g.label_ids),
        &db_path,
    )?;

    let report = assembled.finish().await.map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "收尾完成：会话事件 {} 条，不变量违规 {} 条",
            report.events.len(),
            report.violations.len()
        ),
    );
    emit_report(&state_db, &domain_id)
}
