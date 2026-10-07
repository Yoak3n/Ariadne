//! `generate`：五阶段跑通、结构校验落库、行为信号接线。
//!
//! 三段职责分在三个文件里（本文件只做编排）：
//! - 本文件：骨架模式 / 真跑的阶段循环 + 阶段提示词段切换；
//! - [`super::generate_stages`]：单阶段一轮 + 空正文兜底 + 阶段行为信号；
//! - [`super::generate_build`]：build 阶段的图谱 JSON → 校验 → 落库，以及轮末沉淀。

use std::sync::Arc;

use cos::system_prompt::{PromptSection, PromptSections};

use super::generate_build::{flush_cards_and_signals, handle_build};
use super::generate_stages::{run_stage_once, StageSink};
use super::notes::emit_note;
use super::report::emit_report;
use super::{emit, GenerateArgs};
use crate::agent::{assemble_agent, AgentSetup, AgentTools};
use crate::calibration::Calibration;
use crate::db::{GraphInsert, StateDb};
use crate::llm::LlmSettings;
use crate::pipeline::{PipelineEvent, Stage};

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
        for stage in Stage::ALL {
            let id = stage.id();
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
    let settings = LlmSettings::resolve(llm_config, llm_api_key, llm_base_url, llm_model)
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "LLM 就绪：{} @ {}（key 已解析，不输出）",
            settings.model, settings.base_url
        ),
    );

    // 统一装配：生成线工具面只有 write_card（五阶段是「产出图谱」，不记待补也不改术语表）
    let setup = AgentSetup {
        domain: domain.clone(),
        session_id: format!("gen-{domain}"),
        session_path: Some(session_path.clone()),
        session: None,
        role: "gen".into(),
        // 阶段提示词段在循环里逐阶段切换（见 apply_stage_sections）
        sections: Vec::new(),
        tools: AgentTools::generation(),
        snapshot: None,
        model: settings.model.clone(),
        max_tokens: 16384,
        adapter: Arc::new(settings.build_adapter()),
    };
    let (assembled, tooling) = assemble_agent(setup).await.map_err(cos::AppError::Other)?;
    let agent = assembled.agent.clone();
    let store = tooling.cards.clone();
    emit_note("assemble", "零插件装配完成，write_card 已注册");

    let sections = assembled.app.root.get::<PromptSections>().expect("刚装配");
    let mut graph_insert: Option<GraphInsert> = None;
    for stage in Stage::ALL {
        let id = stage.id();
        apply_stage_sections(&sections, stage);
        emit(&PipelineEvent::StageStart { stage: id });

        let sink = StageSink {
            db: &state_db,
            domain_id: &domain_id,
            session_path: &session_path,
        };
        let outcome = run_stage_once(&agent, &sink, &domain, stage, &calibration).await;

        if stage == Stage::Build {
            graph_insert = handle_build(&state_db, &domain_id, &outcome.reply, &session_path);
        }
        emit(&PipelineEvent::StageEnd { stage: id });
    }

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

/// 应用某一阶段的提示词段（core + 本线角色 + 阶段段）。
///
/// 生成线每阶段换一次 system prompt——`PromptSections::replace` 是**整套替换**，
/// 所以这里按 [`crate::prompts::stage_order`] 的 order 重新铺一遍。
fn apply_stage_sections(sections: &PromptSections, stage: Stage) {
    sections.replace(
        crate::prompts::stage_order(stage)
            .into_iter()
            .map(|(name, text)| PromptSection {
                name: name.to_string(),
                text: text.to_string(),
            })
            .collect(),
    );
}
