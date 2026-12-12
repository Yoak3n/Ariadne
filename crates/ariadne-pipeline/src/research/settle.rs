//! 线① 的**收尾算总账**（从 run.rs 拆出，职责不同：run.rs 管装配与阶段循环，
//! 这里管一轮跑完后的落账）：熔断留痕、未覆盖清单、抓取门槛留痕、卡片落库、
//! 抓取即持久化、会话收尾与最终报告。

use std::path::Path;

use ariadne_agent::domain::{CardStore, EvidenceStore};

use super::budget::{Budget, BudgetTracker};
use super::build::flush_cards_and_signals;
use crate::db::{GraphInsert, ResearchStepRow, StateDb};
use crate::run::{emit_note, emit_report};

/// 收尾所需的全部输入（打包成一个结构，避免参数清单膨胀）。
pub(super) struct Settle<'a> {
    pub budget: Budget,
    pub budget_hit: &'a mut Option<String>,
    pub tracker: &'a mut BudgetTracker,
    pub state_db: &'a StateDb,
    pub domain_id: &'a str,
    pub evidence: &'a EvidenceStore,
    pub store: &'a CardStore,
    pub graph_insert: Option<&'a GraphInsert>,
    pub db_path: &'a Path,
    pub uncovered: Vec<ResearchStepRow>,
    /// 各阶段会话事件合计（拆会话后逐阶段收尾，报告按合计说）。
    pub stage_events: usize,
    /// 各阶段不变量违规合计。
    pub stage_violations: usize,
}

/// 落账与报告（run.rs 阶段循环结束后调用一次）。
pub(super) async fn settle_run(s: Settle<'_>) -> Result<(), cos::AppError> {
    let Settle {
        budget,
        budget_hit,
        tracker,
        state_db,
        domain_id,
        evidence,
        store,
        graph_insert,
        db_path,
        uncovered,
        stage_events,
        stage_violations,
    } = s;

    // 熔断发生过（含检索循环内部的）：把说明补全在交付留痕里。
    if budget_hit.is_none() {
        *budget_hit = budget.breach(tracker.steps(), tracker.elapsed_secs(), tracker.tokens());
    }
    if let Some(detail) = &budget_hit {
        let nodes = state_db
            .list_nodes(domain_id)
            .map(|list| list.len())
            .unwrap_or(0);
        let specs = state_db
            .list_chapter_specs(domain_id)
            .map(|list| list.len())
            .unwrap_or(0);
        emit_note(
            "deliver",
            format!(
                "预算熔断（{detail}）：交付部分框架（图谱 {nodes} 节点 / 分章规格 {specs} 条）+ 未覆盖清单"
            ),
        );
    }

    // 未覆盖清单：非 completed 的 step 逐条留痕（降级交付的「未覆盖区域」）
    for step in &uncovered {
        emit_note(
            "deliver",
            format!(
                "未覆盖 step {}（{}）：{}",
                step.seq, step.status, step.question
            ),
        );
    }

    // 抓取门槛留痕：被拒的抓取（HTTP 失败 / 命中反爬页）逐条记行为信号——
    // 否则事后分不清「没抓到」与「压根没抓」（与落卡门槛同一条道理）。
    let fetch_rejections = evidence.rejections();
    for rejection in &fetch_rejections {
        let _ = state_db.record_signal(domain_id, "check_error", Some("抓取门槛"), rejection, None);
    }
    if !fetch_rejections.is_empty() {
        emit_note(
            "assemble",
            format!(
                "抓取门槛留痕 {} 次（已逐条记为行为信号）",
                fetch_rejections.len()
            ),
        );
    }
    emit_note(
        "assemble",
        format!("本轮抓取台账 {} 条（可核验来源）", evidence.len()),
    );

    // 卡片落库 + 拒收留痕 + 用户标记信号。
    // 续跑可能跳过图谱阶段（图已在库）：标签→行 id 从库里兜底，卡片照常挂载。
    let labels_from_db = if graph_insert.is_none() {
        state_db
            .label_ids(domain_id)
            .map_err(cos::AppError::Other)
            .ok()
    } else {
        None
    };
    let label_ids = graph_insert
        .as_ref()
        .map(|g| &g.label_ids)
        .or(labels_from_db.as_ref());
    flush_cards_and_signals(state_db, domain_id, store, label_ids, db_path)?;

    // 抓取即持久化：台账无条件落 source 表（build 被门槛拒收也不丢真抓记录，
    // 「历史已抓」才能跨 run 建立——证据门槛与续跑的验收依据）。
    // 检索阶段结束时也会调一次（见 run.rs），这里再兜一次，幂等。
    let persisted = persist_fetched(state_db, domain_id, evidence).map_err(cos::AppError::Other)?;
    if persisted > 0 {
        emit_note(
            "assemble",
            format!("抓取台账落库 {persisted} 条（本轮真抓，含门槛拒收轮）"),
        );
    }

    emit_note(
        "assemble",
        format!("收尾完成：各阶段会话事件合计 {stage_events} 条，不变量违规 {stage_violations} 条"),
    );
    if let Some(summary) = state_db
        .plan_summary(domain_id)
        .map_err(cos::AppError::Other)?
    {
        emit_note(
            "report",
            format!(
                "研究计划：完成 {}/{}，受阻 {}，未覆盖 {}",
                summary.completed, summary.total, summary.blocked, summary.uncovered
            ),
        );
    }
    emit_report(state_db, domain_id)
}

/// 检索阶段摘要：计划步骤 + 各步执行结果（截断）——Build 只看这份，不重放检索原文。
///
/// 12 步 × 长结果的会话历史是 xv6 首跑卡在 Build 的直接原因之一；摘要进场后，
/// 编排层再写一条「视野地板」事件，驱动器的 `derive_messages_with_floor` 会裁掉
/// 检索阶段的原始轮次（会话文件仍保留全量）。
pub(super) fn research_digest(db: &StateDb, plan_id: &str) -> Result<String, String> {
    let steps = db.list_steps(plan_id)?;
    if steps.is_empty() {
        return Ok(String::new());
    }
    let mut text = String::from(
        "# 检索阶段摘要（已完成；Build 按这份摘要建图，不要重放检索过程）\n\
         只采信摘要里的来源；需要细节时回读工作区 `sources/` 或用户资料。\n",
    );
    for step in steps {
        let result = step.execution_res.as_deref().unwrap_or("（无结果）");
        text.push_str(&format!(
            "\n## step {}：{}\n{}\n",
            step.seq,
            step.question,
            truncate_chars(result, 800)
        ));
    }
    Ok(text)
}

/// 交付阶段摘要：已落库的图谱压成任务消息块。
///
/// 拆会话后 Deliver 是**新会话**，看不到 Build 的正文；必须从库里把成品图带过去，
/// 否则「输出全景图 / 术语表 / 路径」只能凭空编。来源清单取前 80 条（其余标注略）。
pub(super) fn graph_digest(db: &StateDb, domain_id: &str) -> Result<String, String> {
    let nodes = db.list_nodes(domain_id)?;
    if nodes.is_empty() {
        return Ok(String::new());
    }
    let labels: std::collections::HashMap<&str, &str> = nodes
        .iter()
        .map(|node| (node.id.as_str(), node.label.as_str()))
        .collect();
    let mut text = String::from("# 已落库图谱（交付按这份写，不要重放构建过程）\n## 节点\n");
    for node in &nodes {
        let indent = "  ".repeat(node.depth.saturating_sub(1) as usize);
        text.push_str(&format!(
            "{indent}- {}（第 {} 层，{}）\n",
            node.label, node.depth, node.evidence_grade
        ));
    }
    let edges = db.list_edges(domain_id)?;
    if !edges.is_empty() {
        text.push_str("\n## 边\n");
        let label_of = |id: &str| -> String { labels.get(id).copied().unwrap_or(id).to_string() };
        let note_of = |edge: &crate::db::EdgeRow| -> String {
            edge.note
                .as_deref()
                .filter(|note| !note.trim().is_empty())
                .map(|note| format!("；{note}"))
                .unwrap_or_default()
        };
        let prereqs: Vec<_> = edges.iter().filter(|edge| edge.kind == "prereq").collect();
        if !prereqs.is_empty() {
            text.push_str("前置（先学 → 后学）：\n");
            for edge in prereqs {
                text.push_str(&format!(
                    "- {} → {}{}\n",
                    label_of(&edge.pre_id),
                    label_of(&edge.suc_id),
                    note_of(edge)
                ));
            }
        }
        let related: Vec<_> = edges.iter().filter(|edge| edge.kind != "prereq").collect();
        if !related.is_empty() {
            text.push_str("相关（横向关联，不是前置）：\n");
            for edge in related {
                text.push_str(&format!(
                    "- {} ↔ {}{}\n",
                    label_of(&edge.pre_id),
                    label_of(&edge.suc_id),
                    note_of(edge)
                ));
            }
        }
    }
    let terms = db.list_terms(domain_id)?;
    if !terms.is_empty() {
        text.push_str("\n## 术语表\n");
        for term in &terms {
            let definition = term.definition.as_deref().unwrap_or("（未写解释）");
            text.push_str(&format!(
                "- {}：{}（认识：{}）\n",
                term.term, definition, term.familiarity
            ));
        }
    }
    let sources = db.list_sources(domain_id)?;
    if !sources.is_empty() {
        text.push_str("\n## 来源\n");
        for source in sources.iter().take(80) {
            let url = source.url.as_deref().unwrap_or("");
            text.push_str(&format!(
                "- [{}] {}{}{}\n",
                source.grade,
                source.title,
                if url.is_empty() { "" } else { " " },
                url
            ));
        }
        if sources.len() > 80 {
            text.push_str(&format!("- …（另有 {} 条，略）\n", sources.len() - 80));
        }
    }
    Ok(text)
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// 续跑恢复：从工作区 `sources/*.md` 重建抓取来源（文件头 `# <url>`，文件名 = 内容指纹）。
///
/// 只用于 `resume`：新跑不该继承上一轮的临时落盘；旧版中途停掉会留下
/// 「抓过但库里没有」的空档，这条路径把台账补回来，证据门槛才认得它们。
pub(super) fn recover_workspace_sources(
    state_db: &StateDb,
    domain_id: &str,
    workspace: &Path,
    now: &str,
) -> Result<usize, String> {
    let dir = workspace.join("sources");
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut items: Vec<(String, String, String)> = Vec::new();
    for entry in std::fs::read_dir(&dir)
        .map_err(|error| format!("读抓取落盘目录失败（{}）：{error}", dir.display()))?
    {
        let entry = entry.map_err(|error| format!("读抓取落盘项失败：{error}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let Some(hash) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(url) = text
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("# "))
            .map(str::trim)
            .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
        else {
            continue;
        };
        let body = text.lines().skip(1).collect::<Vec<_>>().join("\n");
        let snippet: String = body.trim().chars().take(200).collect();
        items.push((url.to_string(), hash.to_string(), snippet));
    }
    state_db.persist_recovered_sources(domain_id, &items, now)
}

/// 抓取台账 → `source` 表（幂等；检索阶段结束时与 run 收尾各调一次）。
///
/// 提前落库的动机：Build 可能很慢或中途被打断，台账只在收尾落库的话，
/// 续跑就没有「历史已抓」可核验——实测 xv6 首跑卡在 Build 时库里来源数还是 0。
pub(super) fn persist_fetched(
    state_db: &StateDb,
    domain_id: &str,
    evidence: &EvidenceStore,
) -> Result<usize, String> {
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    state_db.persist_fetched_sources(domain_id, &evidence.list(), &now)
}

/// 证据门槛的「可标【锚定】」清单：本轮抓取台账 ∪ 本领域历史已抓来源。
///
/// 与 `build.rs::check_evidence_gate` 的取数同口径——模型必须**先看见**这份清单
/// 才能引用（它无从得知台账里有什么）；build 的任务消息把它交给模型。
pub(super) fn fetchable_urls(
    db: &StateDb,
    domain_id: &str,
    evidence: &EvidenceStore,
) -> Vec<String> {
    let mut urls: Vec<String> = evidence
        .list()
        .iter()
        .flat_map(|record| record.keys())
        .collect();
    if let Ok(known) = db.fetched_source_urls(domain_id) {
        urls.extend(known);
    }
    urls.sort();
    urls.dedup();
    urls
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_digest_carries_questions_and_results() {
        let db = StateDb::open_in_memory().unwrap();
        let dom = db.ensure_domain("xv6").unwrap();
        let plan = db
            .insert_plan_with_steps(&dom, &[("第 3 章页表".to_string(), None)])
            .unwrap();
        let step = db.list_steps(&plan.plan_id).unwrap()[0].clone();
        db.close_step(&step.id, "completed", "Sv39 三级页表；walk/mappages")
            .unwrap();

        let digest = research_digest(&db, &plan.plan_id).unwrap();
        assert!(digest.contains("第 3 章页表"));
        assert!(digest.contains("Sv39"));
        assert!(
            digest.contains("不要重放检索过程"),
            "摘要说明要禁止重放检索原文"
        );
    }

    #[test]
    fn graph_digest_carries_nodes_edges_and_terms() {
        use ariadne_agent::domain::GraphSubmission;

        let db = StateDb::open_in_memory().unwrap();
        let dom = db.ensure_domain("xv6").unwrap();
        let submission: GraphSubmission = serde_json::from_value(serde_json::json!({
            "nodes": [
                {"id":"R","label":"测试域","depth":1,"evidence":"属推断待验"},
                {"id":"B0","label":"分支0","parent":"R","depth":2,"evidence":"属推断待验"},
                {"id":"B1","label":"分支1","parent":"R","depth":2,"evidence":"属推断待验"},
                {"id":"B2","label":"分支2","parent":"R","depth":2,"evidence":"属推断待验"},
                {"id":"B3","label":"分支3","parent":"R","depth":2,"evidence":"属推断待验"},
                {"id":"B4","label":"分支4","parent":"R","depth":2,"evidence":"属推断待验"},
                {"id":"L0","label":"叶0","parent":"B0","depth":3,"evidence":"属推断待验"}
            ],
            "edges": [{"pre":"B0","suc":"L0","kind":"prereq"}],
            "terms": [{"term":"页表","definition":"虚拟地址到物理地址的映射表","familiarity":"没见过"}],
            "sources": [{"id":"S1","title":"xv6 book","url":"https://example.com","grade":"目录级"}]
        }))
        .unwrap();
        let spec: crate::graph::GraphSpec = submission.into();
        db.insert_graph_with_fetch(&dom, &spec, "gen", &[]).unwrap();

        let digest = graph_digest(&db, &dom).unwrap();
        assert!(digest.contains("测试域"), "{digest}");
        assert!(digest.contains("分支0 → 叶0"), "边要写成标签：{digest}");
        assert!(digest.contains("页表"), "{digest}");
        assert!(digest.contains("xv6 book"), "{digest}");
    }

    #[test]
    fn recovery_reads_url_and_hash_from_workspace_sources() {
        let db = StateDb::open_in_memory().unwrap();
        let dom = db.ensure_domain("xv6").unwrap();
        let dir = std::env::temp_dir().join(format!("ariadne-recover-{}", std::process::id()));
        let sources = dir.join("sources");
        std::fs::create_dir_all(&sources).unwrap();
        std::fs::write(
            sources.join("abc123.md"),
            "# https://example.com/xv6/ch3\n\n页表正文\n",
        )
        .unwrap();

        let count = recover_workspace_sources(&db, &dom, &dir, "now").unwrap();
        assert_eq!(count, 1);
        let rows = db.list_sources(&dom).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].url.as_deref(), Some("https://example.com/xv6/ch3"));
        assert_eq!(rows[0].content_hash.as_deref(), Some("abc123"));
        assert!(rows[0].snippet.as_deref().unwrap().contains("页表"));
        assert_eq!(
            recover_workspace_sources(&db, &dom, &dir, "now").unwrap(),
            0,
            "重复恢复应幂等"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
