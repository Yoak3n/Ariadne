//! 收尾报告：11 表概览 + 落卡判据分布 + 行为信号统计。
//!
//! 落卡判据的可观测化就落在这里——分布能看出「三类理由是否真的被区分开」。
//!
//! 从 `cli/report.rs` 上移：它是**读侧渲染**，不是 CLI 专属——线① 跑完要发它，
//! 所以不能留在 `cli/` 里让领域层反向依赖；如今 `ariadne-cli`（库外交付面）也用它。

use std::collections::BTreeMap;

use crate::db::StateDb;
use crate::output::emit;
use crate::pipeline::PipelineEvent;

/// 输出收尾报告（跑完一轮后调用）。
pub fn emit_report(db: &StateDb, domain_id: &str) -> Result<(), cos::AppError> {
    let overview = db.overview(domain_id).map_err(cos::AppError::Other)?;
    emit(&PipelineEvent::Note {
        stage: "report",
        message: format!(
            "状态库概览: {}",
            serde_json::to_string(&overview).unwrap_or_default()
        ),
    });

    for column in ["reason", "origin", "source_grade"] {
        let dist = db
            .card_distribution(domain_id, column)
            .map_err(cos::AppError::Other)?;
        let text = if dist.is_empty() {
            "（空）".to_string()
        } else {
            dist.iter()
                .map(|b| format!("{}={}", b.key, b.count))
                .collect::<Vec<_>>()
                .join(" ")
        };
        emit(&PipelineEvent::Note {
            stage: "report",
            message: format!("落卡分布[{column}]: {text}"),
        });
    }

    let signals = db.list_signals(domain_id).map_err(cos::AppError::Other)?;
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    for s in &signals {
        *by_kind.entry(s.kind.as_str()).or_default() += 1;
    }
    emit(&PipelineEvent::Note {
        stage: "report",
        message: format!("行为信号 {} 条: {by_kind:?}", signals.len()),
    });
    Ok(())
}
