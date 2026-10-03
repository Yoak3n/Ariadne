//! 费曼检查 IPC 命令（线③）。
//!
//! 薄适配：解析库路径与 LLM 配置 → 调 core → 回 `CheckReport`。
//! 与主干对话一样是**长耗时命令**（一次 LLM 往返），前端要按长任务处理。

use ariadne_pipeline::check::CheckReport;

use crate::config::llm::chat_llm_settings;
use crate::core::learning_check;

use super::learning::resolve_db;

/// 跑一次费曼检查：把你的复述对着 DAG 比对（`node` 传节点 id 或节点原名）。
#[tauri::command]
pub async fn learning_check(
    db: Option<String>,
    domain: String,
    node: String,
    explanation: String,
) -> Result<CheckReport, String> {
    let db_path = resolve_db(db);
    let llm = chat_llm_settings()?;
    log::info!(
        "[check] 费曼检查：领域={domain} 目标={node} 复述={} 字 库={}",
        explanation.trim().chars().count(),
        db_path.display()
    );
    let report = learning_check::check(&db_path, &domain, &node, &explanation, llm).await?;
    log::info!(
        "[check] 判定={} 缺 {} / 错 {}；新待补 {} / 信号 {} / 生命周期推进 {}",
        report.verdict,
        report.missing.len(),
        report.wrong.len(),
        report.pending_created,
        report.signals,
        report.advanced
    );
    Ok(report)
}
