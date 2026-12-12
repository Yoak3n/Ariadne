//! `chat`：主干陪伴 agent 跑一轮（线②交流线）。

use std::path::PathBuf;
use std::sync::Arc;

use cos::AppError;

use super::ChatArgs;
use ariadne_pipeline::chat::trunk::{chat_turn, ChatRequest};
use ariadne_pipeline::run::approval::{ApprovalBroker, ApprovalContext, ApprovalSink, ShellPolicy};
use ariadne_pipeline::run::emit;
use ariadne_pipeline::run::PipelineEvent;
use ariadne_pipeline::run::{LlmArgs, LlmSettings};

/// 跑一轮：读状态 → 压摘要 → 一轮 → 沉淀回库 → 打印。
pub(super) async fn run(args: ChatArgs) -> Result<(), AppError> {
    let config_path = args.llm_config.clone();
    let llm = LlmSettings::resolve(LlmArgs {
        config: args.llm_config,
        api_key: args.llm_api_key,
        base_url: args.llm_base_url,
        model: args.llm_model,
    })
    .map_err(AppError::Other)?;
    // CLI 没有弹窗：Confirm 类按 --allow-risky 自动决议，Deny 类在工具层直接拒。
    let broker = Arc::new(ApprovalBroker::new());
    let sink_broker = broker.clone();
    let allow_risky = args.allow_risky;
    let sink: ApprovalSink = Arc::new(move |prompt| {
        eprintln!(
            "\n[需要确认] {}\n  目录：{}\n  原因：{}",
            prompt.command, prompt.cwd, prompt.reason
        );
        if allow_risky {
            eprintln!("  --allow-risky：放行");
        } else {
            eprintln!("  未加 --allow-risky：拒绝（要放行请重跑并加该参数）");
        }
        sink_broker.resolve(&prompt.call_id, allow_risky);
    });
    let approval = Some(ApprovalContext {
        broker,
        sink: Some(sink),
        policy: ShellPolicy::default(),
    });
    // 与桌面端同根：状态库缺省在应用数据目录，会话目录与库同目录（chat-<slug>）。
    let db_path = PathBuf::from(args.db.unwrap_or_else(|| {
        ariadne_pipeline::run::app_data_dir()
            .join("state.db")
            .display()
            .to_string()
    }));
    let base = db_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let session_dir = base.join(format!(
        "chat-{}",
        ariadne_pipeline::run::slugify_domain(&args.domain)
    ));

    let where_ = match args.branch.as_deref() {
        Some(branch) => format!("支线 {branch}"),
        None => "主干".into(),
    };
    emit(&PipelineEvent::Note {
        stage: "chat",
        message: format!(
            "{where_}一轮：领域「{}」← {}（模型 {}，上下文来自状态库）",
            args.domain,
            db_path.display(),
            llm.model
        ),
    });

    let turn = chat_turn(ChatRequest {
        domain: args.domain.clone(),
        db_path,
        session_dir,
        message: args.say,
        references: Vec::new(),
        branch: args.branch,
        ask_term: None,
        llm,
        // CLI 不转增量与活动：正文在轮末随事件给出（要逐字看，用桌面端）
        on_delta: None,
        on_activity: None,
        config_path,
        approval,
        resume_turn: None,
        cancel: None,
    })
    .await
    .map_err(AppError::Other)?;

    if let Some(warning) = &turn.session_warning {
        emit(&PipelineEvent::Note {
            stage: "chat",
            message: format!("会话降级：{warning}（本轮从空会话开始）"),
        });
    }
    for trace in &turn.tool_trace {
        emit(&PipelineEvent::Note {
            stage: "chat",
            message: format!("工具轨迹: {trace}"),
        });
    }
    if let Some(error) = &turn.error {
        emit(&PipelineEvent::Note {
            stage: "chat",
            message: format!("阶段错误: {error}"),
        });
    }

    // 回复正文走 stdout 原文（人要读的），事件走 JSON Lines
    println!("\n{}\n", turn.reply.trim());

    emit(&PipelineEvent::Note {
        stage: "chat",
        message: format!(
            "沉淀：卡片 {} / 待补 {} / 术语 {} / 门槛拒收 {}；不变量违规 {}；会话 {}",
            turn.cards,
            turn.pending,
            turn.terms,
            turn.rejections,
            turn.violations,
            turn.session_path
        ),
    });
    if turn.folded > 0 {
        emit(&PipelineEvent::Note {
            stage: "chat",
            message: format!("主干视野含 {} 条已折叠支线摘要", turn.folded),
        });
    }
    if !turn.has_sediment() {
        emit(&PipelineEvent::Note {
            stage: "chat",
            message: "本轮四张表没有可指认的更新（按设计口径，这种会话是噪音）".into(),
        });
    }
    Ok(())
}
