//! 断点续跑的路由（P2）：领域行解析、阶段跳过判据。
//!
//! 「取第一个未完成 step」的步骤级路由在 [`super::investigate`]；这里管的是
//! **阶段级**：哪些阶段在续跑时不必重跑（有可判定的「已完成」证据时）。
//!
//! 会话不再跨 run 续载：拆会话后每阶段/步骤从头开（阶段产物已落库，续跑靠
//! [`resume_skip`] 与 DB 里的 `execution_res` / 图谱 / 规格判断，不靠重放对话）。

use crate::db::StateDb;
use crate::run::emit_note;
use crate::run::Stage;

/// 领域行路由：续跑复用**同一学习需求**的最新行；新跑新建一行（历史不覆盖）。
///
/// `request` 是用户的学习需求提示词（稳定键）；课程名由 agent 推断后写在 `domain.title`。
pub(super) fn resolve_domain(
    db: &StateDb,
    request: &str,
    resume: bool,
) -> Result<String, cos::AppError> {
    if !resume {
        return db.ensure_domain(request).map_err(cos::AppError::Other);
    }
    let Some(id) = db.find_domain_id(request).map_err(cos::AppError::Other)? else {
        return Err(cos::AppError::Other(format!(
            "没有可续跑的学习需求「{request}」：先跑一次不带 --resume 的 generate"
        )));
    };
    emit_note("assemble", format!("续跑：复用领域行 {id}"));
    Ok(id)
}

/// 续跑时跳过的阶段（测试便捷入口；运行期用 [`resume_skip_with`]）。
#[cfg(test)]
pub(super) fn resume_skip(db: &StateDb, domain_id: &str, stage: Stage) -> Option<&'static str> {
    resume_skip_with(db, domain_id, stage, false)
}

/// 同上；`regrow` = 重新规划（已有计划也重跑 Plan）。
pub(super) fn resume_skip_with(
    db: &StateDb,
    domain_id: &str,
    stage: Stage,
    regrow: bool,
) -> Option<&'static str> {
    if regrow && stage == Stage::Plan {
        return None;
    }
    match stage {
        // 消歧只在**已有推断课程名**时跳过；上次跑到一半没命名则补跑，把名字补上。
        Stage::Disambiguate => db
            .domain_has_title(domain_id)
            .ok()
            .filter(|has_title| *has_title)
            .map(|_| "已有课程名"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{tests_fixture, ChapterSpecInput};

    fn seeded() -> (StateDb, String) {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("续跑域").unwrap();
        db.insert_graph(&domain_id, &tests_fixture::sample_spec(), "gen")
            .unwrap();
        (db, domain_id)
    }

    fn spec(node_id: &str, order: i64) -> ChapterSpecInput {
        ChapterSpecInput {
            node_id: node_id.to_string(),
            role: "节".to_string(),
            order_index: order,
            objectives: vec![],
            scope_in: vec![],
            scope_out: vec![],
            prereqs: vec![],
            terms: vec![],
            evidence_ids: vec![],
            length_budget: None,
            acceptance: vec![],
            status: "ready".to_string(),
        }
    }

    #[test]
    fn build_is_not_skipped_without_live_nodes() {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("空域").unwrap();
        assert_eq!(resume_skip(&db, &domain_id, Stage::Build), None);
    }

    #[test]
    fn build_is_skipped_with_live_nodes() {
        let (db, domain_id) = seeded();
        assert_eq!(
            resume_skip(&db, &domain_id, Stage::Build),
            Some("图谱已在库")
        );
    }

    #[test]
    fn spec_is_not_skipped_with_partial_coverage() {
        let (db, domain_id) = seeded();
        let first = db.list_nodes(&domain_id).unwrap()[0].id.clone();
        db.upsert_chapter_spec(&domain_id, &spec(&first, 0))
            .unwrap();
        assert_eq!(resume_skip(&db, &domain_id, Stage::Spec), None);
    }

    #[test]
    fn spec_is_skipped_only_when_all_live_nodes_covered() {
        let (db, domain_id) = seeded();
        let nodes = db.list_nodes(&domain_id).unwrap();
        assert!(!nodes.is_empty());
        for (index, node) in nodes.iter().enumerate() {
            db.upsert_chapter_spec(&domain_id, &spec(&node.id, index as i64))
                .unwrap();
        }
        assert_eq!(
            resume_skip(&db, &domain_id, Stage::Spec),
            Some("分章规格已覆盖全部节点")
        );
    }

    #[test]
    fn spec_is_not_skipped_without_nodes() {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("空域").unwrap();
        assert_eq!(resume_skip(&db, &domain_id, Stage::Spec), None);
    }
}
