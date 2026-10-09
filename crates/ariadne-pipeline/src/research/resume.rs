//! 断点续跑的路由（P2）：领域行解析、会话续载、阶段跳过判据。
//!
//! 「取第一个未完成 step」的步骤级路由在 [`super::investigate`]；这里管的是
//! **阶段级**：哪些阶段在续跑时不必重跑（有可判定的「已完成」证据时）。

use cos::session::Session;

use crate::calibration::Calibration;
use crate::db::StateDb;
use crate::output::emit_note;
use crate::pipeline::Stage;

/// 领域行路由：续跑复用同名最新行（校准取库内记录）；新跑新建一行（历史不覆盖）。
pub(super) fn resolve_domain(
    db: &StateDb,
    domain: &str,
    resume: bool,
    calibration: Calibration,
) -> Result<(String, Calibration), cos::AppError> {
    if !resume {
        let id = db
            .ensure_domain(domain, &calibration.to_json())
            .map_err(cos::AppError::Other)?;
        return Ok((id, calibration));
    }
    let Some(id) = db.find_domain_id(domain).map_err(cos::AppError::Other)? else {
        return Err(cos::AppError::Other(format!(
            "没有可续跑的领域「{domain}」：先跑一次不带 --resume 的 generate"
        )));
    };
    let (_, calibration_json) = db
        .domain_info(&id)
        .map_err(cos::AppError::Other)?
        .ok_or_else(|| cos::AppError::Other(format!("领域行 {id} 读取失败")))?;
    emit_note(
        "assemble",
        format!("续跑：复用领域行 {id}（校准取库内记录，不重跑咨询阶段）"),
    );
    Ok((id, Calibration::from_json(&calibration_json)))
}

/// 续跑时接既有会话日志（模型看得见此前轮次）；日志读不动按错误处理，不静默重开。
pub(super) fn load_resume_session(path: &str, domain: &str) -> Result<Option<Session>, String> {
    let path = std::path::Path::new(path);
    if !path.exists() {
        return Ok(None);
    }
    let (header, events) = cos::session::load_jsonl(path)
        .map_err(|e| format!("会话日志读不动（{}）: {e}", path.display()))?;
    Ok(Some(Session::from_events_at(
        format!("gen-{domain}"),
        events,
        header.created_at_ms,
    )))
}

/// 续跑时跳过的阶段（只在这些阶段有「已完成」的可判定证据时跳）。
pub(super) fn resume_skip(db: &StateDb, domain_id: &str, stage: Stage) -> Option<&'static str> {
    match stage {
        Stage::Disambiguate | Stage::Calibrate => Some("咨询阶段不重跑（校准已在领域行）"),
        Stage::Plan => db
            .active_plan(domain_id)
            .ok()
            .flatten()
            .map(|_| "已有研究计划"),
        Stage::Build => db
            .has_live_nodes(domain_id)
            .ok()
            .filter(|exists| *exists)
            .map(|_| "图谱已在库"),
        Stage::Spec => {
            let nodes = db.list_nodes(domain_id).ok()?;
            if nodes.is_empty() {
                return None;
            }
            let covered: std::collections::HashSet<String> = db
                .list_chapter_specs(domain_id)
                .ok()?
                .into_iter()
                .map(|spec| spec.node_id)
                .collect();
            nodes
                .iter()
                .all(|node| covered.contains(&node.id))
                .then_some("分章规格已覆盖全部节点")
        }
        _ => None,
    }
}
