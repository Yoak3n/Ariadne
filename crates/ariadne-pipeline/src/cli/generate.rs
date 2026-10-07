//! `generate`：五阶段跑通、结构校验落库、行为信号接线。

use std::path::PathBuf;
use std::sync::Arc;

use cos::system_prompt::{PromptSection, PromptSections};
use cos::{
    assemble, finish_with, run_turn, AgentOptions, AgentRegistry, CreateAgentOptions, RunConfig,
    UserMessage,
};

use super::report::emit_report;
use super::task::stage_task;
use super::{brief, emit, session_seq, GenerateArgs};
use crate::calibration::Calibration;
use crate::db::{GraphInsert, StateDb};
use crate::llm::LlmSettings;
use crate::pipeline::{PipelineEvent, Stage};
use crate::prompts::stage_order;
use crate::store::CardStore;
use crate::tools::WriteCardTool;

/// 跑一次生成：装配 → （骨架 | 五阶段）→ 落库 → 报告。
pub(super) async fn run(args: GenerateArgs) -> Result<(), cos::AppError> {
    let GenerateArgs {
        domain,
        live,
        llm_api_key,
        llm_base_url,
        llm_model,
        llm_config,
        db,
        purpose,
        level,
        budget,
    } = args;
    let calibration = Calibration::from_parts(purpose, level, budget);

    // 零插件装配（装配面收回内部：只经 cos::assemble，不读任何插件清单）
    // 会话 JSONL = 事实源：落盘到 runs/（历史/投影分层的"历史"一侧）
    std::fs::create_dir_all("runs")
        .map_err(|e| cos::AppError::Other(format!("创建 runs/ 目录失败: {e}")))?;
    let session_path = format!("runs/session-{domain}.jsonl");
    // 链接锚点 + 选 Ariadne 自有驱动器（而不是 cos 缺省的 `loop`）。
    let _ = ariadne_agent::anchor();
    let config = RunConfig {
        config_path: None,
        dump_config: false,
        session_id: format!("gen-{domain}"),
        prompt: None,
        session_path: Some(session_path.clone()),
        cancel: None,
        llm: None,
        agent_llm: None,
        agent_driver: Some(ariadne_agent::ARIADNE_LOOP_DRIVER_ID.to_string()),
        patch_files: Vec::new(),
    };
    let assembled = assemble(&config).await?;

    // 自有工具注册（门槛在工具层；creator 走系统注入）
    let store = Arc::new(CardStore::new());
    assembled
        .root
        .get::<cos::tools::ToolRegistry>()
        .expect("刚装配")
        .register(Arc::new(WriteCardTool::new(store.clone())))?;

    emit_note("assemble", format!("领域「{domain}」：零插件装配完成，write_card 已注册"));
    emit_note("assemble", format!("校准三参数：{}", calibration.to_line()));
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
        for stage in Stage::ALL {
            let id = stage.id();
            emit(&PipelineEvent::StageStart { stage: id });
            emit_note(id, "骨架阶段：占位（--live 接真实 LLM）");
            emit(&PipelineEvent::StageEnd { stage: id });
        }
        return Ok(());
    }

    // 学习状态库（schema 投影：11 张表）
    let db_path = PathBuf::from(db.unwrap_or_else(|| format!("runs/state-{domain}.db")));
    let state_db = StateDb::open(&db_path).map_err(cos::AppError::Other)?;
    let domain_id = state_db
        .ensure_domain(&domain, &calibration.to_json())
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!("学习状态库就绪：{}（domain {domain_id}）", db_path.display()),
    );

    // 真跑：LLM 设置（key 来自参数或本地配置文件，不走环境变量）→ 适配器 → agent（角色 gen）
    let settings = LlmSettings::resolve(llm_config, llm_api_key, llm_base_url, llm_model)
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "LLM 就绪：{} @ {}（key 已解析，不输出）",
            settings.model, settings.base_url
        ),
    );
    let agent = assembled
        .root
        .get::<AgentRegistry>()
        .expect("刚装配")
        .create(CreateAgentOptions {
            session: None,
            session_id: format!("gen-{domain}"),
            options: AgentOptions {
                provider: None,
                model: Some(settings.model.clone()),
                max_tokens: Some(16384),
                role: Some("gen".into()),
            },
            adapter: Arc::new(settings.build_adapter()),
        })
        .await?;
    let sections = assembled.root.get::<PromptSections>().expect("刚装配");

    // 五阶段：每阶段应用一套「段 + order」，跑一轮
    let mut graph_insert: Option<GraphInsert> = None;
    for stage in Stage::ALL {
        let id = stage.id();
        sections.replace(
            stage_order(stage)
                .into_iter()
                .map(|(name, text)| PromptSection {
                    name: name.to_string(),
                    text: text.to_string(),
                })
                .collect(),
        );
        emit(&PipelineEvent::StageStart { stage: id });
        let mut summary =
            run_turn(&agent, UserMessage::new(stage_task(&domain, stage, &calibration)), None).await;
        // 空正文兜底：deepseek-v4.1-flash 偶发只推演不落正文（仅 thinking 块即结束）
        if summary.error.is_none() && summary.reply.trim().is_empty() {
            emit_note(id, "正文为空（模型仅推演未落正文），催促重试一次");
            summary = run_turn(
                &agent,
                UserMessage::new("请把上一步的结论以正文形式完整输出（不要只在思考中推演）。"),
                None,
            )
            .await;
        }
        if let Some(error) = &summary.error {
            emit_note(id, format!("阶段失败: {error}"));
        }
        for trace in &summary.tool_trace {
            emit_note(id, format!("工具轨迹: {trace}"));
        }
        emit_note(
            id,
            format!(
                "回复（{} 字符）: {}",
                summary.reply.chars().count(),
                summary.reply
            ),
        );

        // 行为信号接线：消歧 / 校准阶段问出的问题（指回事件流行号）
        if matches!(stage, Stage::Disambiguate | Stage::Calibrate) {
            let detail = brief(&summary.reply, 120);
            if !detail.is_empty() {
                let seq = session_seq(&session_path);
                let _ = state_db.record_signal(
                    &domain_id,
                    "question_asked",
                    Some(id),
                    &detail,
                    seq.as_deref(),
                );
            }
        }
        if stage == Stage::Build {
            graph_insert = handle_build(&state_db, &domain_id, &summary.reply, &session_path);
        }
        emit(&PipelineEvent::StageEnd { stage: id });
    }

    // 卡片落库（anchor_node 按标签解析到图节点；解析不到留 NULL）
    let empty_map = std::collections::HashMap::new();
    let label_ids = graph_insert
        .as_ref()
        .map(|g| &g.label_ids)
        .unwrap_or(&empty_map);
    let card_count = state_db
        .flush_cards(&domain_id, &store.list(), label_ids)
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "学习状态落库完成：卡片 {card_count} 张 → {}",
            db_path.display()
        ),
    );
    for c in store.list() {
        if c.reason == "用户标记" {
            let _ = state_db.record_signal(&domain_id, "user_mark", Some("落卡"), &c.concept, None);
        }
    }

    // 落卡门槛拒收留痕：判据不只在落下的卡上可见，被拦的尝试同样要可见——
    // 否则事后分不清模型是「没想落」还是「想落被拦」。
    let rejections = store.rejections();
    for r in &rejections {
        let _ = state_db.record_signal(
            &domain_id,
            "check_error",
            Some("落卡门槛"),
            &format!("{} — {}（{}）", r.concept, r.detail, r.code),
            None,
        );
    }
    if !rejections.is_empty() {
        emit_note(
            "assemble",
            format!("落卡门槛拒收 {} 次（已逐条记为行为信号）", rejections.len()),
        );
    }

    let report = finish_with(&assembled, &agent, &config).await?;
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

/// 构建阶段：图谱 JSON → 工具层结构校验 → 落库（不合规拒收）。
fn handle_build(
    db: &StateDb,
    domain_id: &str,
    reply: &str,
    session_path: &str,
) -> Option<GraphInsert> {
    let spec = match crate::graph::parse_graph(reply) {
        Ok(spec) => spec,
        Err(e) => {
            emit_note("build", format!("图谱 JSON 解析失败（不落库）: {e}"));
            return None;
        }
    };

    let violations = crate::graph::validate(&spec);
    if !violations.is_empty() {
        // 结构校验违规 → behavior_signal（检查错哪类）
        let seq = session_seq(session_path);
        for violation in &violations {
            emit_note("build", format!("结构校验违规: {violation}"));
            let _ = db.record_signal(
                domain_id,
                "check_error",
                Some("结构校验"),
                violation,
                seq.as_deref(),
            );
        }
        emit_note("build", "结构校验未通过，本 run 图谱不落库");
        return None;
    }

    match db.insert_graph(domain_id, &spec, "gen") {
        Ok(g) => {
            emit_note(
                "build",
                format!(
                    "结构校验通过；落库：节点 {} / 边 {} / 来源 {} / 节点↔来源 {} / 术语 {} / 术语前置 {} / 路径记录 {}",
                    g.node_count, g.edge_count, g.source_count, g.link_count, g.term_count,
                    g.prereq_count, g.path_entry_count
                ),
            );
            // 岔路记录 → behavior_signal
            for entry in &spec.path_entries {
                if entry.kind == "digression" {
                    let _ = db.record_signal(domain_id, "digression", Some("路径"), &entry.note, None);
                }
            }
            Some(g)
        }
        Err(e) => {
            emit_note("build", format!("落库失败: {e}"));
            None
        }
    }
}

/// 输出一条 note 事件。
fn emit_note(stage: &'static str, message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage,
        message: message.into(),
    });
}
