//! 校准三参数 IPC 命令：读当前值 / 回填真实值（线①的输入，生成后也能改）。

use crate::core::learning_calibration::{self, CalibrationView};

use super::learning::resolve_db;

/// 当前领域的校准三参数（三项 + 哪几项还是代填假设）。
#[tauri::command]
pub fn learning_calibration(db: Option<String>, domain: Option<String>) -> Result<CalibrationView, String> {
    learning_calibration::read(&resolve_db(db), domain.as_deref())
}

/// 回填校准：只覆盖真正给了值的项（空串 = 这次不动它）；返回回填后的视图。
#[tauri::command]
pub fn learning_backfill_calibration(
    db: Option<String>,
    domain: Option<String>,
    purpose: Option<String>,
    level: Option<String>,
    budget: Option<String>,
) -> Result<CalibrationView, String> {
    let view = learning_calibration::backfill(
        &resolve_db(db),
        domain.as_deref(),
        purpose,
        level,
        budget,
    )?;
    log::info!(
        "[calibration] 回填：用途={} 基础={} 预算={}（仍为代填 {:?}）",
        view.purpose,
        view.level,
        view.budget,
        view.pending
    );
    Ok(view)
}
