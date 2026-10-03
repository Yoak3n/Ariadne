//! 校准三参数的桌面端读与回填（线①的真实输入）。
//!
//! 不碰 Tauri 句柄——收 `&Path`，所以能直接 `cargo test`。
//! 合并规则（只覆盖给了值的项、来源标注）全在 `ariadne_pipeline::calibration`，
//! 这里只做「打开库 → 解析领域行 → 转调 → 回 IPC 形状」。

use std::path::Path;

use serde::Serialize;

use ariadne_pipeline::calibration::Calibration;

use super::learning_state::{open, resolve_domain_row};

/// 校准的 IPC 形状：三项分开给（前端要分别显示与编辑），并标出哪几项还是假设。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalibrationView {
    /// 学习用途。
    pub purpose: String,
    /// 已有基础。
    pub level: String,
    /// 时间预算。
    pub budget: String,
    /// 仍是代填假设的字段名（用途 / 基础 / 预算）。
    pub pending: Vec<String>,
    /// 三项是否都还是代填假设。
    pub placeholder: bool,
}

impl CalibrationView {
    /// 由领域模型转 IPC 形状。
    pub fn of(calibration: &Calibration) -> Self {
        Self {
            purpose: calibration.purpose.clone(),
            level: calibration.level.clone(),
            budget: calibration.budget.clone(),
            pending: calibration
                .pending_fields()
                .into_iter()
                .map(str::to_string)
                .collect(),
            placeholder: calibration.is_placeholder(),
        }
    }
}

/// 读当前领域的校准。
pub fn read(path: &Path, domain: Option<&str>) -> Result<CalibrationView, String> {
    let db = open(path)?;
    let domain_id = resolve_domain_row(&db, domain)?;
    let (_, json) = db
        .domain_info(&domain_id)?
        .ok_or_else(|| "领域行读不到校准".to_string())?;
    Ok(CalibrationView::of(&Calibration::from_json(&json)))
}

/// 回填校准（只覆盖真正给了值的项）；返回回填后的视图。
pub fn backfill(
    path: &Path,
    domain: Option<&str>,
    purpose: Option<String>,
    level: Option<String>,
    budget: Option<String>,
) -> Result<CalibrationView, String> {
    let db = open(path)?;
    let domain_id = resolve_domain_row(&db, domain)?;
    let (_, json) = db
        .domain_info(&domain_id)?
        .ok_or_else(|| "领域行读不到校准".to_string())?;
    let merged = Calibration::from_json(&json).merged_with(purpose, level, budget);
    if !db.update_calibration(&domain_id, &merged.to_json())? {
        return Err("领域行在写入前消失（并发改了库？）".to_string());
    }
    Ok(CalibrationView::of(&merged))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_pipeline::db::StateDb;

    fn temp_db(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ariadne-calib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python", &Calibration::placeholder().to_json())
            .unwrap();
        path
    }

    #[test]
    fn backfill_merges_and_marks_what_is_still_a_placeholder() {
        let path = temp_db("backfill");

        let before = read(&path, None).unwrap();
        assert!(before.placeholder);
        assert_eq!(before.pending.len(), 3);

        let after = backfill(
            &path,
            None,
            Some(" 上手写项目 ".into()),
            None,
            Some(String::new()),
        )
        .unwrap();
        assert_eq!(after.purpose, "上手写项目");
        assert_eq!(after.pending, vec!["基础", "预算"]);
        assert!(!after.placeholder);

        // 再读一次：回填真的落库了
        assert_eq!(read(&path, None).unwrap(), after);
    }

    #[test]
    fn unknown_domain_is_an_error_not_a_silent_no_op() {
        let path = temp_db("nodomain");
        assert!(read(&path, Some("Rust")).is_err());
        assert!(backfill(&path, Some("Rust"), Some("x".into()), None, None).is_err());
    }
}
