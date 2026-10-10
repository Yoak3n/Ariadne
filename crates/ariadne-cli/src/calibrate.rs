//! `calibrate`：回填校准三参数（用途 / 基础 / 预算）。
//!
//! 生成后也能改：`calibration_json` 是**投影里的真实输入**，回填 = 覆写它并在 `来源`
//! 上标注「用户回填」，`仍为代填的字段` 逐项列明，便于之后复验（重跑生成线比对图谱深浅）。
//! 只覆盖真正给了值的项——没答的那项保持原样，不被顺手写空。

use std::path::PathBuf;

use cos::AppError;

use super::CalibrateArgs;
use ariadne_pipeline::calibration::Calibration;
use ariadne_pipeline::db::StateDb;
use ariadne_pipeline::output::emit;
use ariadne_pipeline::pipeline::PipelineEvent;

/// 回填并打印前后对照。
pub(super) fn run(args: CalibrateArgs) -> Result<(), AppError> {
    let db_path = PathBuf::from(
        args.db
            .clone()
            .unwrap_or_else(|| format!("runs/state-{}.db", args.domain)),
    );
    let db = StateDb::open(&db_path).map_err(AppError::Other)?;
    let domain_id = db
        .resolve_domain_id(Some(&args.domain))
        .map_err(AppError::Other)?
        .ok_or_else(|| {
            AppError::Other(format!(
                "状态库 {} 里没有领域「{}」",
                db_path.display(),
                args.domain
            ))
        })?;

    let (_, before_json) = db
        .domain_info(&domain_id)
        .map_err(AppError::Other)?
        .ok_or_else(|| AppError::Other("领域行读不到校准".into()))?;
    let before = Calibration::from_json(&before_json);
    let after = before.merged_with(args.purpose, args.level, args.budget);

    emit_note(format!("回填前：{}", before.to_line()));
    if after == before {
        emit_note("没有变化（没给 --purpose / --level / --budget，或给的值与现值相同）");
        return Ok(());
    }
    let written = db
        .update_calibration(&domain_id, &after.to_json())
        .map_err(AppError::Other)?;
    if !written {
        return Err(AppError::Other("领域行在写入前消失（并发改了库？）".into()));
    }

    emit_note(format!(
        "回填后：{}（仍为代填：{:?}）",
        after.to_line(),
        after.pending_fields()
    ));
    emit_note(format!(
        "已写回 {}（来源：{}）——想复验就带上这三个参数重跑 generate",
        db_path.display(),
        if after.is_placeholder() {
            "代填假设（待回填）"
        } else {
            "用户回填"
        }
    ));
    Ok(())
}

/// 输出一条 note 事件。
fn emit_note(message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage: "calibrate",
        message: message.into(),
    });
}
