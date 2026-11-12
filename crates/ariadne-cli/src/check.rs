//! `check`：费曼检查跑一轮（线③）——你的复述对着 DAG 比对。

use std::path::PathBuf;

use cos::AppError;

use super::CheckArgs;
use ariadne_pipeline::check::{check_turn, CheckRequest};
use ariadne_pipeline::run::emit;
use ariadne_pipeline::run::PipelineEvent;
use ariadne_pipeline::run::{LlmArgs, LlmSettings};

/// 取复述：`--say` / `--file` 二选一。
fn explanation(args: &CheckArgs) -> Result<String, AppError> {
    match (args.say.as_deref(), args.file.as_deref()) {
        (Some(say), None) => Ok(say.to_string()),
        (None, Some(file)) => std::fs::read_to_string(file)
            .map_err(|e| AppError::Other(format!("读复述文件 {file} 失败: {e}"))),
        (None, None) => Err(AppError::Other(
            "要给出你的复述：--say \"…\" 或 --file 复述.txt".into(),
        )),
        (Some(_), Some(_)) => Err(AppError::Other("--say 与 --file 只能给一个".into())),
    }
}

/// 跑一次检查：读邻域 → 一轮 → 判定落库 → 打印。
pub(super) async fn run(args: CheckArgs) -> Result<(), AppError> {
    let text = explanation(&args)?;
    let llm = LlmSettings::resolve(LlmArgs {
        config: args.llm_config,
        api_key: args.llm_api_key,
        base_url: args.llm_base_url,
        model: args.llm_model,
    })
    .map_err(AppError::Other)?;
    let db_path = PathBuf::from(args.db.clone().unwrap_or_else(|| {
        ariadne_pipeline::run::app_data_dir()
            .join("state.db")
            .display()
            .to_string()
    }));
    // 与桌面端同规则：检查日志与状态库同目录，整包搬走不漏。
    let base = db_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let log_path = PathBuf::from(args.log.clone().unwrap_or_else(|| {
        base.join(format!(
            "check-{}.jsonl",
            ariadne_pipeline::run::slugify_domain(&args.domain)
        ))
        .display()
        .to_string()
    }));

    emit_note(format!(
        "费曼检查：领域「{}」，目标概念「{}」，复述 {} 字（模型 {}）",
        args.domain,
        args.node,
        text.trim().chars().count(),
        llm.model
    ));

    let report = check_turn(CheckRequest {
        domain: args.domain.clone(),
        db_path,
        log_path,
        node: args.node.clone(),
        explanation: text,
        llm,
    })
    .await
    .map_err(AppError::Other)?;

    for trace in &report.tool_trace {
        emit_note(format!("工具轨迹: {trace}"));
    }
    // 短回复走 stdout 原文（人要读的），事件走 JSON Lines
    println!("\n{}\n", report.reply.trim());

    emit_note(format!(
        "判定：{}（讲到 {} / 缺 {} / 错 {}）",
        report.verdict,
        report.covered.len(),
        report.missing.len(),
        report.wrong.len()
    ));
    for item in &report.missing {
        emit_note(format!("缺：{} — {}", item.node, item.why));
    }
    for item in &report.wrong {
        emit_note(format!("错：{} — 改：{}", item.point, item.fix));
    }
    if let Some(advice) = &report.advice {
        emit_note(format!("建议：{advice}"));
    }
    emit_note(format!(
        "落库：新待补 {} / 重复跳过 {} / 行为信号 {} / 生命周期推进 {}",
        report.pending_created, report.pending_duplicate, report.signals, report.advanced
    ));
    emit_note(format!(
        "事实源：{} 第 {} 行；不变量违规 {}",
        report.log_path, report.log_seq, report.violations
    ));
    if let Some(error) = &report.error {
        emit_note(format!("阶段错误: {error}"));
    }
    Ok(())
}

/// 输出一条 note 事件。
fn emit_note(message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage: "check",
        message: message.into(),
    });
}
