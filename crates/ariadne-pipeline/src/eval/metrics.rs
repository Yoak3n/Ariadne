//! 指标采样（P5）：从状态库 + 会话事实源收「可比数字」。
//!
//! 双轨口径（docs §6.9 第 5 条）：端到端指标（token / 墙钟 / 引用三态）+ 阶段
//! checkpoint 指标（计划步骤 / 分章规格覆盖率）分开记，后者能定位是哪一段掉了。

use std::path::Path;

use crate::db::StateDb;

/// 一条 query 的评测指标（报告与对照的原子单位）。
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct QueryMetrics {
    /// 端到端墙钟（秒）。
    pub wall_secs: u64,
    /// 会话 token（input + output；适配器没报 usage 的轮次不计）。
    pub tokens: u64,
    // —— 阶段 checkpoint ——
    /// 图谱节点数。
    pub nodes: usize,
    /// 一级分支数（深度 2）。
    pub branches: usize,
    /// 分章规格条数。
    pub specs: usize,
    /// 规格未覆盖的节点数。
    pub spec_missing: usize,
    /// 计划步骤总数。
    pub steps_total: usize,
    /// 计划已完成步骤。
    pub steps_completed: usize,
    /// 计划受阻步骤。
    pub steps_blocked: usize,
    // —— 引用三态（无 / 有 / 支持）——
    /// 没有任何来源引用的节点数。
    pub citations_none: usize,
    /// 有引用但都没真抓过的节点数。
    pub citations_present: usize,
    /// 有已抓来源支持的节点数。
    pub citations_supported: usize,
    // —— 来源台账 ——
    /// 来源总数。
    pub sources: usize,
    /// 其中真抓过的条数。
    pub sources_fetched: usize,
}

/// 采样一条 query 的指标（`session_path` 不存在时 token 记 0）。
pub(super) fn collect(
    db: &StateDb,
    domain_id: &str,
    session_path: &Path,
    wall_secs: u64,
) -> Result<QueryMetrics, String> {
    let nodes = db.list_nodes(domain_id)?;
    let specs = db.list_chapter_specs(domain_id)?;
    let covered: std::collections::HashSet<&str> =
        specs.iter().map(|s| s.node_id.as_str()).collect();
    let sources = db.list_sources(domain_id)?;

    let mut metrics = QueryMetrics {
        wall_secs,
        nodes: nodes.len(),
        branches: nodes.iter().filter(|n| n.depth == 2).count(),
        specs: specs.len(),
        spec_missing: nodes
            .iter()
            .filter(|n| !covered.contains(n.id.as_str()))
            .count(),
        sources: sources.len(),
        sources_fetched: sources.iter().filter(|s| s.fetched_at.is_some()).count(),
        ..Default::default()
    };

    if let Some(plan) = db.active_plan(domain_id)? {
        for step in db.list_steps(&plan.id)? {
            metrics.steps_total += 1;
            match step.status.as_str() {
                "completed" => metrics.steps_completed += 1,
                "blocked" => metrics.steps_blocked += 1,
                _ => {}
            }
        }
    }

    for (_node_id, has_any, supported) in db.node_citation_states(domain_id)? {
        if supported {
            metrics.citations_supported += 1;
        } else if has_any {
            metrics.citations_present += 1;
        } else {
            metrics.citations_none += 1;
        }
    }

    metrics.tokens = session_tokens_of(session_path);
    Ok(metrics)
}

/// 会话 JSONL 的 token 合计（读不动记 0——评测不该被日志读失败打断）。
fn session_tokens_of(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    match cos::session::load_jsonl(path) {
        Ok((_header, events)) => session_tokens_from_events(&events),
        Err(_) => 0,
    }
}

fn session_tokens_from_events(events: &[cos::session::SessionEvent]) -> u64 {
    use cos::session::SessionEventData;
    events
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::AssistantMessage { usage, .. } => *usage,
            _ => None,
        })
        .map(|usage| usage.input_tokens + usage.output_tokens)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests_fixture::sample_spec;
    use ariadne_agent::domain::FetchRecord;

    /// 采样：节点/分支/来源/引用三态/规格覆盖/计划步骤。
    #[test]
    fn collect_reads_all_checkpoint_axes() {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("评测域", "{}").unwrap();
        let url = "https://docs.python.org/3/tutorial/";
        let fetched = vec![FetchRecord {
            requested: url.to_string(),
            url: url.to_string(),
            title: "T".to_string(),
            content_hash: "h".to_string(),
            snippet: "s".to_string(),
            chars: 10,
            truncated: false,
        }];
        db.insert_graph_with_fetch(&domain_id, &sample_spec(), "gen", &fetched)
            .unwrap();
        let insert = db
            .insert_plan_with_steps(
                &domain_id,
                &[
                    ("一".to_string(), None),
                    ("二".to_string(), None),
                    ("三".to_string(), None),
                ],
            )
            .unwrap();
        let steps = db.list_steps(&insert.plan_id).unwrap();
        db.close_step(&steps[0].id, "completed", "x").unwrap();
        db.close_step(&steps[1].id, "blocked", "y").unwrap();

        let metrics = collect(&db, &domain_id, Path::new("runs/不存在.jsonl"), 42).unwrap();
        assert_eq!(metrics.wall_secs, 42);
        assert_eq!(metrics.nodes, 3);
        assert_eq!(metrics.branches, 2);
        assert_eq!(metrics.sources, 1);
        assert_eq!(metrics.sources_fetched, 1);
        assert_eq!(metrics.citations_supported, 1, "语言基础挂了已抓来源");
        assert_eq!(metrics.citations_none, 2, "其余节点没有引用");
        assert_eq!(metrics.steps_total, 3);
        assert_eq!((metrics.steps_completed, metrics.steps_blocked), (1, 1));
        assert_eq!(metrics.specs, 0);
        assert_eq!(metrics.spec_missing, 3);
        assert_eq!(metrics.tokens, 0, "会话不存在记 0");
    }
}
