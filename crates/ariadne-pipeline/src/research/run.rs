//! 线① 主流程：装配 → （骨架 | 六阶段）→ 落库 → 收尾报告。
//!
//! 从 `cli/generate.rs` 搬到线① 领域模块：**CLI 只做参数适配，编排属于领域层**
//! （与 `chat/`、`check/` 同形）。阶段循环本身只认 [`STAGES`] 这张表；
//! 「检索执行」阶段是有界循环（逐条 step），见 [`super::investigate`]。
//!
//! **一阶段一会话**：阶段之间只靠落库产物交接（计划 / `execution_res` / 图谱 /
//! 分章规格 / 工作区），每阶段从空会话开始——不再把前面阶段的工具结果背进后一阶段
//! （见 [`super::stage_agent`]）。检索阶段进一步按 step 各开一个会话。
//!
//! **断点续跑**（`resume`）：复用同名领域的最新状态——跳过消歧、
//! 已有计划不重规划、已完成步不重做（「取第一个未完成 step」）。新跑仍是一跑一新 domain 行。

use std::sync::Arc;

use ariadne_agent::domain::{
    AskUserTool, ChapterSpecStore, CloseStepTool, CourseTitleStore, EvidenceStore, FinishGraphTool,
    GraphStore, PlanStore, SubmitChapterSpecTool, SubmitCourseTitleTool, SubmitGraphTool,
    SubmitPlanTool,
};

use super::budget::{self, BudgetTracker};
use super::build_retry::run_build_stage;
use super::fanout::{ChildBudget, FanoutSetup, SpawnResearchTool, MAX_CONCURRENT};
use super::investigate;
use super::params::Params;
use super::plan::run_plan_stage;
use super::prepare::{self, PrepareInput};
use super::resume::resume_skip_with;
use super::settle::{self, fetchable_urls};
use super::stage_agent::{AgentOpener, StageAgents};
use super::stages::{Sink, STAGES};
use super::title::resolve_course_title;
use super::turn::{run_stage_once, StageContext, StageSink};
use crate::assemble::AgentTools;
use crate::db::{GraphInsert, ResearchStepRow};
use crate::run::{emit, emit_note};
use crate::run::{PipelineEvent, Stage};

use cos::llm::LlmAdapter;
use cos::tools::Tool;

/// 跑一次生成：装配 → （骨架 | 六阶段）→ 落库 → 报告。
pub async fn run(params: Params) -> Result<(), cos::AppError> {
    let Params {
        domain,
        domain_id,
        brief,
        ask,
        live,
        resume,
        regrow,
        db,
        budget,
        work_dir,
        fanout,
        references: reference_inputs,
        course_dir,
        cancel,
        llm,
    } = params;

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

    // 运行环境与输入（库 / 目录 / LLM / 检索 / 浏览器 / 工作区 / 参考资料）
    let prepared = prepare::prepare(PrepareInput {
        domain: domain.clone(),
        domain_id,
        resume,
        db,
        work_dir,
        course_dir,
        references: reference_inputs,
        llm,
    })
    .await?;
    let prepare::Prepared {
        work_dir,
        slug,
        db_path,
        state_db,
        domain_id,
        course_title,
        settings,
        search,
        renderer,
        workspace,
        fs_root,
        references,
    } = prepared;
    let mut course_title = course_title;
    let has_search = search.is_some();
    let brief = brief.unwrap_or_default();
    let framework = super::framework::framework_digest(&state_db, &domain_id)
        .map_err(cos::AppError::Other)?
        .unwrap_or_default();

    // 统一装配：线① 工具面 = 落卡 + 抓取台账 + 检索（可选）+ 工作区文件
    //         + 研究计划工具（submit_plan / close_step）+ spawn_research。
    //
    // 台账**提前自建**：父的 fetch_source 与 fan-out 子探测共用同一个 EvidenceStore，
    // 子的抓取在回收时逐条并入——flush（handle_build / flush_cards_and_signals）才盖到 source 表。
    let adapter: Arc<dyn LlmAdapter> = settings.build_resilient_adapter(&format!("gen-{slug}"));
    let evidence = Arc::new(EvidenceStore::new());
    let plan_store = Arc::new(PlanStore::new());
    let spec_store = Arc::new(ChapterSpecStore::new());
    let title_store = Arc::new(CourseTitleStore::new());
    let graph_store = Arc::new(GraphStore::new());
    let spawn_tool: Arc<dyn Tool> = Arc::new(SpawnResearchTool::new(FanoutSetup {
        parent_agent_id: format!("gen-{slug}"),
        workspace: workspace.clone().into(),
        fs_root: fs_root.clone().into(),
        search: search.clone(),
        renderer: renderer.clone(),
        evidence: evidence.clone(),
        adapter: adapter.clone(),
        model: settings.model.clone(),
        budget: ChildBudget::default(),
    }));
    let mut tools = AgentTools::research(
        fs_root.clone(),
        workspace.clone(),
        search,
        renderer,
        evidence,
    )
    .with(Arc::new(SubmitPlanTool::new(plan_store.clone())))
    .with(Arc::new(CloseStepTool::new(plan_store.clone())))
    .with(Arc::new(SubmitChapterSpecTool::new(spec_store.clone())))
    .with(Arc::new(SubmitCourseTitleTool::new(title_store.clone())))
    .with(Arc::new(SubmitGraphTool::new(graph_store.clone())))
    .with(Arc::new(FinishGraphTool::new(graph_store.clone())));
    if fanout {
        tools = tools.with(spawn_tool);
    }
    if let Some(ask) = ask {
        tools = tools.with(Arc::new(AskUserTool::new(ask)));
    }
    // 工具面里的仓储在阶段之间共享（卡片 / 证据 / 计划 / 规格都是同一份）。
    let store = tools.cards.clone();
    let evidence = tools.evidence.clone();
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

    // 阶段工厂：共享同一套工具面与仓储；每个阶段开自己的会话（见 stage_agent.rs）。
    let agents = StageAgents::new(
        &work_dir,
        &slug,
        tools,
        adapter,
        settings.model.clone(),
        65536,
    )
    .map_err(cos::AppError::Other)?;

    let mut tracker = BudgetTracker::new();
    let mut budget_hit: Option<String> = None;
    let mut graph_insert: Option<GraphInsert> = None;
    let mut uncovered: Vec<ResearchStepRow> = Vec::new();
    // 检索阶段摘要：Build 只看它，不重放检索原文（检索已在各自 step 会话里跑完）。
    let mut research_digest = String::new();
    let mut stage_events = 0usize;
    let mut stage_violations = 0usize;
    // 核心产物缺口：跑完仍缺就返回失败（不再把「所有阶段都失败」报成 Ok）。
    let mut fatal: Vec<String> = Vec::new();
    for spec in &STAGES {
        let stage = spec.stage;
        let id = stage.id();
        if resume {
            if let Some(reason) = resume_skip_with(&state_db, &domain_id, stage, regrow) {
                emit_note("assemble", format!("续跑：跳过阶段「{id}」（{reason}）"));
                continue;
            }
        }
        // 硬上限门：已经到顶就不再叫新轮（检索执行在循环内自行熔断，不在此拦）。
        // 合成阶段（spec / deliver）例外：图谱建好后必须跑完，否则课程没有分章规格、
        // 教学线开不了讲——比多跑十分钟更糟。
        if stage != Stage::Investigate && !stage.is_synthesis() {
            let breach = budget.breach(tracker.steps(), tracker.elapsed_secs(), tracker.tokens());
            if let Some(detail) = breach {
                emit_note(
                    "assemble",
                    format!("预算熔断（{detail}）：跳过阶段「{id}」"),
                );
                budget_hit.get_or_insert(detail);
                continue;
            }
        }
        // 消歧读**用户需求**；其余阶段读 agent 已经推断出的课程名。
        let stage_domain = if stage == Stage::Disambiguate {
            domain.as_str()
        } else {
            course_title.as_str()
        };
        emit(&PipelineEvent::StageStart { stage: id });

        // 检索执行自己按 step 开会话；其余阶段一个阶段一个会话。
        if spec.sink == Sink::Steps {
            match state_db
                .active_plan(&domain_id)
                .map_err(cos::AppError::Other)?
            {
                Some(plan) => {
                    // 续跑：blocked 是「被预算暂停」，不是「已完成」。把预算熔断的
                    // step 重新拾起继续跑；非预算原因的 blocked 不动（避免撞同一堵墙）。
                    if resume {
                        let reopened = state_db
                            .reopen_budget_blocked_steps(&plan.id)
                            .map_err(cos::AppError::Other)?;
                        if reopened > 0 {
                            emit_note(
                                "investigate",
                                format!(
                                    "续跑：重新拾起 {reopened} 个预算熔断的 step（继续跑，不重置图谱）"
                                ),
                            );
                        }
                    }
                    let soft = budget.investigate();
                    let outcome = investigate::run_investigate(
                        investigate::Investigate {
                            agents: &agents,
                            db: &state_db,
                            domain_id: &domain_id,
                            cancel: cancel.clone(),
                            plan: &plan,
                            store: &plan_store,
                            budget: &soft,
                            references: &references,
                            brief: &brief,
                            framework: &framework,
                        },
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
                    // 提前落台账：Build 可能很慢/被打断，续跑要靠「历史已抓」过证据门槛。
                    let persisted = settle::persist_fetched(&state_db, &domain_id, &evidence)
                        .map_err(cos::AppError::Other)?;
                    if persisted > 0 {
                        emit_note(
                            "investigate",
                            format!("抓取台账提前落库 {persisted} 条（Build / 续跑可用）"),
                        );
                    }
                    research_digest = settle::research_digest(&state_db, &plan.id)
                        .map_err(cos::AppError::Other)?;
                    if !research_digest.is_empty() {
                        emit_note(
                            "investigate",
                            "检索摘要就绪（Build 任务消息携带；会话已按 step 隔离）",
                        );
                    }
                }
                None => emit_note(
                    "investigate",
                    "没有可执行的研究计划（计划阶段未产出）；跳过检索循环",
                ),
            }
            emit(&PipelineEvent::StageEnd { stage: id });
            continue;
        }

        let stage_agent = agents.open(stage, id).await.map_err(cos::AppError::Other)?;
        let sink = StageSink {
            db: &state_db,
            domain_id: &domain_id,
            session_id: stage_agent.session_id(),
            session: stage_agent.agent().session(),
            cancel: cancel.clone(),
        };
        let ctx = StageContext {
            domain: stage_domain,
            workspace: &workspace,
            references: &references,
            brief: &brief,
            framework: &framework,
        };
        match spec.sink {
            Sink::Signal => {
                let fetched = fetchable_urls(&state_db, &domain_id, &evidence);
                // 交付是新会话：把已落库图谱压成任务消息带过去（否则看不到成品图）。
                let extra = if stage == Stage::Deliver {
                    settle::graph_digest(&state_db, &domain_id).map_err(cos::AppError::Other)?
                } else {
                    String::new()
                };
                let _ =
                    run_stage_once(stage_agent.agent(), &sink, stage, &fetched, &ctx, &extra).await;
            }
            Sink::Plan => {
                let plan = run_plan_stage(stage_agent.agent(), &plan_store, &sink, &ctx).await;
                if plan.is_none() {
                    fatal.push(format!("阶段「{id}」未产出研究计划"));
                }
            }
            Sink::Steps => unreachable!("检索执行按 step 拆会话，已在上面分支处理"),
            Sink::Graph => {
                graph_insert = run_build_stage(
                    stage_agent.agent(),
                    &sink,
                    stage,
                    &ctx,
                    &evidence,
                    &research_digest,
                    &graph_store,
                )
                .await;
                if graph_insert.is_none() {
                    fatal.push(format!(
                        "阶段「{id}」未产出图谱（校验未通过或模型调用失败）"
                    ));
                }
            }
            Sink::Specs => {
                match super::spec::run_spec_stage(
                    stage_agent.agent(),
                    &state_db,
                    &domain_id,
                    &spec_store,
                    &sink,
                    stage_domain,
                    &brief,
                )
                .await
                {
                    Ok(outcome) => {
                        emit_note(
                            "spec",
                            format!(
                                "分章规格：落库 {}，拒收 {}，未覆盖 {} 个节点",
                                outcome.accepted, outcome.rejected, outcome.missing
                            ),
                        );
                        if outcome.graph_empty {
                            fatal.push(format!("阶段「{id}」图谱为空，分章规格未产出"));
                        } else {
                            let has_nodes = state_db
                                .list_nodes(&domain_id)
                                .map(|nodes| !nodes.is_empty())
                                .unwrap_or(false);
                            if has_nodes && outcome.accepted == 0 {
                                fatal.push(format!("阶段「{id}」未落库任何分章规格"));
                            }
                        }
                    }
                    // 规格阶段的错误也进 fatal，让 settle_run 照常收尾再返回失败；
                    // 不用 `?` 提前中断，报告与抓取台账才不会丢。
                    Err(error) => fatal.push(format!("阶段「{id}」分章规格失败：{error}")),
                }
            }
        }
        // 消歧跑完：把 agent 推断的课程名落库，后续阶段与 UI 都用它。
        if stage == Stage::Disambiguate {
            course_title = resolve_course_title(
                stage_agent.agent(),
                &sink,
                &state_db,
                &domain_id,
                &domain,
                &title_store,
            )
            .await?;
        }
        // 本阶段 token 计入全程口径，然后落盘本阶段会话。
        tracker.add_tokens(budget::session_tokens(stage_agent.agent().session()));
        if let Some(report) = stage_agent.finish().await.map_err(cos::AppError::Other)? {
            stage_events += report.events.len();
            stage_violations += report.violations.len();
        }
        emit(&PipelineEvent::StageEnd { stage: id });

        // Build 真的跑过却没产出图：Spec / Deliver 没有输入，直接收尾
        // （resume / 预算跳过在尾部之前 continue，不会走到这里）。
        if stage == Stage::Build && graph_insert.is_none() {
            break;
        }
    }

    // 收尾算总账（熔断留痕 / 未覆盖 / 门槛留痕 / 落库 / 报告）——实现住 settle.rs
    settle::settle_run(settle::Settle {
        budget,
        budget_hit: &mut budget_hit,
        tracker: &mut tracker,
        state_db: &state_db,
        domain_id: &domain_id,
        evidence: &evidence,
        store: &store,
        graph_insert: graph_insert.as_ref(),
        db_path: &db_path,
        uncovered,
        stage_events,
        stage_violations,
    })
    .await?;

    // 报告先落，再报失败：桌面端/CLI 都该看到「这轮没产出」，而不是 Ok(())。
    if !fatal.is_empty() {
        return Err(cos::AppError::Other(format!(
            "生成未完成：{}",
            fatal.join("；")
        )));
    }
    Ok(())
}
