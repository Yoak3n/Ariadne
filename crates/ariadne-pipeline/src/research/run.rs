//! 线① 主流程：装配 → （骨架 | 六阶段）→ 落库 → 收尾报告。
//!
//! 从 `cli/generate.rs` 搬到线① 领域模块：**CLI 只做参数适配，编排属于领域层**
//! （与 `chat/`、`check/` 同形）。阶段循环本身只认 [`STAGES`] 这张表；
//! 「检索执行」阶段是有界循环（逐条 step），见 [`super::investigate`]。
//!
//! **断点续跑**（`resume`）：复用同名领域的最新状态——跳过咨询阶段（校准已在领域行）、
//! 已有计划不重规划、已完成步不重做（「取第一个未完成 step」）。新跑仍是一跑一新 domain 行。

use std::sync::Arc;

use cos::system_prompt::PromptSections;

use ariadne_agent::domain::{
    ChapterSpecStore, CloseStepTool, EvidenceStore, PlanStore, SubmitChapterSpecTool,
    SubmitPlanTool,
};

use super::budget::{self, Budget, BudgetTracker};
use super::build::{flush_cards_and_signals, handle_build};
use super::fanout::{ChildBudget, FanoutSetup, SpawnResearchTool, MAX_CONCURRENT};
use super::investigate;
use super::plan::run_plan_stage;
use super::resume::{load_resume_session, resolve_domain, resume_skip};
use super::stages::{apply_sections, Sink, STAGES};
use super::turn::{run_stage_once, StageSink};
use crate::agent::{assemble_agent, AgentSetup, AgentTools};
use crate::calibration::Calibration;
use crate::db::{GraphInsert, ResearchStepRow, StateDb};
use crate::llm::LlmSettings;
use crate::output::{emit, emit_note};
use crate::pipeline::{PipelineEvent, Stage};
use crate::report::emit_report;

use cos::llm::LlmAdapter;
use cos::tools::Tool;

/// 线① 的一次运行参数（CLI 只负责把 clap 结构映射成它）。
pub struct Params {
    /// 领域名（如 Python）。
    pub domain: String,
    /// 真跑：接真实 LLM；缺省为骨架模式（只走事件流）。
    pub live: bool,
    /// 断点续跑：复用同名领域的最新状态（中断后重跑用；已完成步不重做）。
    pub resume: bool,
    /// 学习状态库路径（缺省 `<work_dir>/state-<domain>.db`）。
    pub db: Option<String>,
    /// 三上限（P4 预算熔断；到顶交付部分框架 + 未覆盖清单）。
    pub budget: Budget,
    /// 产物目录（会话 / 研究笔记 / 缺省库；CLI 缺省 `runs`，桌面端传应用数据目录）。
    pub work_dir: Option<String>,
    /// 是否挂 `spawn_research` 子探测（false = 单 agent 基线；评测对照用）。
    pub fanout: bool,
    /// 取消标志（桌面端「停止」用；置位后当前轮与在途工具被协作打断）。
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// 校准三参数。
    pub calibration: Calibration,
    /// LLM 设置来源（原样交给 [`LlmSettings::resolve`]）。
    pub llm: LlmArgs,
}

/// LLM 侧参数：key 只从参数或本地配置文件来，不走环境变量。
#[derive(Clone)]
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

/// 跑一次生成：装配 → （骨架 | 六阶段）→ 落库 → 报告。
pub async fn run(params: Params) -> Result<(), cos::AppError> {
    let Params {
        domain,
        live,
        resume,
        db,
        budget,
        work_dir,
        fanout,
        cancel,
        calibration,
        llm,
    } = params;

    // 会话 JSONL = 事实源：落盘到产物目录（历史/投影分层的"历史"一侧）
    let work_dir = work_dir.unwrap_or_else(|| "runs".to_string());
    std::fs::create_dir_all(&work_dir)
        .map_err(|e| cos::AppError::Other(format!("创建产物目录 {work_dir} 失败: {e}")))?;
    let session_path = format!("{work_dir}/session-{domain}.jsonl");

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

    // 学习状态库（schema 投影：11 张业务表 + 研究计划两表）
    let db_path =
        std::path::PathBuf::from(db.unwrap_or_else(|| format!("{work_dir}/state-{domain}.db")));
    let state_db = StateDb::open(&db_path).map_err(cos::AppError::Other)?;
    let (domain_id, calibration) = resolve_domain(&state_db, &domain, resume, calibration)?;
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
    let workspace = format!("{work_dir}/research-{domain}");
    std::fs::create_dir_all(&workspace)
        .map_err(|e| cos::AppError::Other(format!("创建研究笔记工作区 {workspace} 失败: {e}")))?;

    // 会话：续跑接既有会话日志（模型看得见此前轮次）；新跑从空会话开始
    let session = if resume {
        load_resume_session(&session_path, &domain).map_err(cos::AppError::Other)?
    } else {
        None
    };

    // 统一装配：线① 工具面 = 落卡 + 抓取台账 + 检索（可选）+ 工作区文件
    //         + 研究计划工具（submit_plan / close_step）+ spawn_research。
    //
    // 台账**提前自建**：父的 fetch_source 与 fan-out 子探测共用同一个 EvidenceStore，
    // 子的抓取在回收时逐条并入——flush（handle_build / flush_cards_and_signals）才盖到 source 表。
    let adapter: Arc<dyn LlmAdapter> = Arc::new(settings.build_adapter());
    let evidence = Arc::new(EvidenceStore::new());
    let plan_store = Arc::new(PlanStore::new());
    let spec_store = Arc::new(ChapterSpecStore::new());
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
    let mut tools = AgentTools::research(workspace.clone(), search, evidence)
        .with(Arc::new(SubmitPlanTool::new(plan_store.clone())))
        .with(Arc::new(CloseStepTool::new(plan_store.clone())))
        .with(Arc::new(SubmitChapterSpecTool::new(spec_store.clone())));
    if fanout {
        tools = tools.with(spawn_tool);
    }
    let setup = AgentSetup {
        domain: domain.clone(),
        session_id: format!("gen-{domain}"),
        session_path: Some(session_path.clone()),
        session,
        role: "gen".into(),
        // 初始给第一阶段的段（装配即合法——装配处会校验「core 在最前」）；
        // 循环里每阶段开头整套替换成本阶段段（见 stages::apply_sections）。
        sections: crate::prompts::stage_order(Stage::Disambiguate),
        tools,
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
            "零插件装配完成：落卡 / 抓取台账 / 工作区文件{}；计划工具 submit_plan + close_step、\
             规格工具 submit_chapter_spec{}",
            if has_search {
                " / web_search"
            } else {
                "（无检索后端）"
            },
            if fanout {
                format!("、子探测 spawn_research 可用（并发 ≤{MAX_CONCURRENT}）")
            } else {
                "（单 agent 基线：未挂子探测）".to_string()
            }
        ),
    );

    let sections = assembled.app.root.get::<PromptSections>().expect("刚装配");
    let mut tracker = BudgetTracker::new();
    let mut budget_hit: Option<String> = None;
    let mut graph_insert: Option<GraphInsert> = None;
    let mut uncovered: Vec<ResearchStepRow> = Vec::new();
    for spec in &STAGES {
        let stage = spec.stage;
        let id = stage.id();
        if resume {
            if let Some(reason) = resume_skip(&state_db, &domain_id, stage) {
                emit_note("assemble", format!("续跑：跳过阶段「{id}」（{reason}）"));
                continue;
            }
        }
        // 硬上限门：已经到顶就不再叫新轮（检索执行在循环内自行熔断，不在此拦）。
        if stage != Stage::Investigate {
            let tokens = budget::session_tokens(agent.session());
            if let Some(detail) = budget.breach(tracker.steps(), tracker.elapsed_secs(), tokens) {
                emit_note(
                    "assemble",
                    format!("预算熔断（{detail}）：跳过阶段「{id}」"),
                );
                budget_hit.get_or_insert(detail);
                continue;
            }
        }
        apply_sections(&sections, stage).map_err(cos::AppError::Other)?;
        emit(&PipelineEvent::StageStart { stage: id });

        let sink = StageSink {
            db: &state_db,
            domain_id: &domain_id,
            session_path: &session_path,
            cancel: cancel.clone(),
        };
        match spec.sink {
            Sink::Signal => {
                let _ = run_stage_once(&agent, &sink, &domain, stage, &calibration).await;
            }
            Sink::Plan => {
                let _ = run_plan_stage(
                    &agent,
                    &state_db,
                    &domain_id,
                    &plan_store,
                    &sink,
                    &domain,
                    &calibration,
                )
                .await;
            }
            Sink::Steps => match state_db
                .active_plan(&domain_id)
                .map_err(cos::AppError::Other)?
            {
                Some(plan) => {
                    let outcome = investigate::run_investigate(
                        &agent,
                        &sink,
                        &plan,
                        &plan_store,
                        &budget.investigate(),
                        &mut tracker,
                    )
                    .await
                    .map_err(cos::AppError::Other)?;
                    emit_note(
                        "investigate",
                        format!(
                            "计划执行完成：完成 {}/{}，受阻 {}",
                            outcome.completed,
                            outcome.completed + outcome.uncovered.len(),
                            outcome.blocked
                        ),
                    );
                    uncovered = outcome.uncovered;
                }
                None => emit_note(
                    "investigate",
                    "没有可执行的研究计划（计划阶段未产出）；跳过检索循环",
                ),
            },
            Sink::Graph => {
                let outcome = run_stage_once(&agent, &sink, &domain, stage, &calibration).await;
                let fetched = evidence.list();
                graph_insert = handle_build(
                    &state_db,
                    &domain_id,
                    &outcome.reply,
                    &session_path,
                    &fetched,
                );
            }
            Sink::Specs => {
                let outcome = super::spec::run_spec_stage(
                    &agent,
                    &state_db,
                    &domain_id,
                    &spec_store,
                    &sink,
                    &domain,
                )
                .await
                .map_err(cos::AppError::Other)?;
                emit_note(
                    "spec",
                    format!(
                        "分章规格：落库 {}，拒收 {}，未覆盖 {} 个节点",
                        outcome.accepted, outcome.rejected, outcome.missing
                    ),
                );
            }
        }
        emit(&PipelineEvent::StageEnd { stage: id });
    }

    // 熔断发生过（含检索循环内部的）：把说明补全在交付留痕里。
    if budget_hit.is_none() {
        let tokens = budget::session_tokens(agent.session());
        budget_hit = budget.breach(tracker.steps(), tracker.elapsed_secs(), tokens);
    }
    if let Some(detail) = &budget_hit {
        let nodes = state_db
            .list_nodes(&domain_id)
            .map(|list| list.len())
            .unwrap_or(0);
        let specs = state_db
            .list_chapter_specs(&domain_id)
            .map(|list| list.len())
            .unwrap_or(0);
        emit_note(
            "deliver",
            format!(
                "预算熔断（{detail}）：交付部分框架（图谱 {nodes} 节点 / 分章规格 {specs} 条）+ 未覆盖清单"
            ),
        );
    }

    // 未覆盖清单：非 completed 的 step 逐条留痕（降级交付的「未覆盖区域」）
    for step in &uncovered {
        emit_note(
            "deliver",
            format!(
                "未覆盖 step {}（{}）：{}",
                step.seq, step.status, step.question
            ),
        );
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

    // 卡片落库 + 拒收留痕 + 用户标记信号。
    // 续跑可能跳过图谱阶段（图已在库）：标签→行 id 从库里兜底，卡片照常挂载。
    let labels_from_db = if graph_insert.is_none() {
        state_db
            .label_ids(&domain_id)
            .map_err(cos::AppError::Other)
            .ok()
    } else {
        None
    };
    let label_ids = graph_insert
        .as_ref()
        .map(|g| &g.label_ids)
        .or(labels_from_db.as_ref());
    flush_cards_and_signals(&state_db, &domain_id, &store, label_ids, &db_path)?;

    let report = assembled.finish().await.map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "收尾完成：会话事件 {} 条，不变量违规 {} 条",
            report.events.len(),
            report.violations.len()
        ),
    );
    if let Some(summary) = state_db
        .plan_summary(&domain_id)
        .map_err(cos::AppError::Other)?
    {
        emit_note(
            "report",
            format!(
                "研究计划：完成 {}/{}，受阻 {}，未覆盖 {}",
                summary.completed, summary.total, summary.blocked, summary.uncovered
            ),
        );
    }
    emit_report(&state_db, &domain_id)
}
