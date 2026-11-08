//! 线① 的「构建」出口与轮末沉淀：`submit_graph` 提交 → 校验 → 落库，卡片与行为信号。
//!
//! 从 `cli/generate_build.rs` 搬到线① 领域模块。这里的硬约束只有一条：
//! **校验不过整块拒收**——违规逐条记成行为信号，但图谱不进库。
//! 拒收不是终点：编排层（[`super::build_retry`]）会把违规清单回给模型重做。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ariadne_agent::domain::{CardStore, FetchRecord, GraphStore};

use crate::db::{GraphInsert, StateDb};
use crate::graph::{evidence_gate, validate, GraphSpec};
use crate::run::emit_note;

/// 构建阶段的评估结果。
pub(super) enum BuildOutcome {
    /// 校验与落库都通过。
    Inserted(GraphInsert),
    /// 可打回的拒收：违规清单回给模型重做。
    Rejected {
        /// 门槛名（提交收尾 / 结构校验 / 证据门槛）。
        kind: &'static str,
        /// 逐条违规。
        reasons: Vec<String>,
    },
    /// 不可打回（落库 IO 失败）：重做没有意义。
    Failed,
}

/// 构建阶段：取走 `submit_graph` 收集的图谱 → 工具层结构校验 → 落库（不合规拒收）。
///
/// `fetched` 是本轮**抓取台账**（`fetch_source` 抓过的页）：落库时用它给 `source`
/// 盖上 `content_hash` / `snippet` / `fetched_at`——模型凭记忆写的 URL 这三列为空，
/// 二者一眼可辨（空**不是**拒收条件）。
pub(super) fn handle_build(
    db: &StateDb,
    domain_id: &str,
    store: &GraphStore,
    event_seq: &str,
    fetched: &[FetchRecord],
    primary_fingerprint: Option<&str>,
) -> BuildOutcome {
    if !store.is_finished() {
        // 没 finish 也要清空：下一版从空仓储重新提交，避免半批残留导致 id 重复。
        let _ = store.take();
        emit_note("build", "未调用 finish_graph（本版不落库）");
        return BuildOutcome::Rejected {
            kind: "提交",
            reasons: vec!["没有调用 finish_graph 收尾；全部 submit_graph 提交后必须调用它".into()],
        };
    }
    let spec: GraphSpec = store.take().into();

    let violations = validate(&spec);
    if !violations.is_empty() {
        // 结构校验违规 → behavior_signal（检查错哪类）
        let seq = Some(event_seq);
        for violation in &violations {
            emit_note("build", format!("结构校验违规: {violation}"));
            let _ = db.record_signal(domain_id, "check_error", Some("结构校验"), violation, seq);
        }
        emit_note("build", "结构校验未通过（本版不落库）");
        return BuildOutcome::Rejected {
            kind: "结构校验",
            reasons: violations,
        };
    }

    // 教材模式：每个非根节点都要引用主教材并带 locator（只在用户显式给了主教材时启用）。
    if let Some(fingerprint) = primary_fingerprint {
        let gaps = super::textbook::check_coverage(&spec, fingerprint);
        if !gaps.is_empty() {
            let seq = Some(event_seq);
            for gap in &gaps {
                emit_note("build", format!("教材锚点缺口: {gap}"));
                let _ = db.record_signal(domain_id, "check_error", Some("教材锚点"), gap, seq);
            }
            emit_note(
                "build",
                "教材锚点未覆盖（本版不落库：每个非根节点都要引用主教材并写 locator）",
            );
            return BuildOutcome::Rejected {
                kind: "教材锚点",
                reasons: gaps,
            };
        }
    }

    // 证据硬门槛（docs §6.5）：声称锚定必须带已抓取的来源，否则整块拒收。
    let violations = check_evidence_gate(db, domain_id, &spec, fetched);
    if !violations.is_empty() {
        let seq = Some(event_seq);
        for violation in &violations {
            emit_note("build", format!("证据门槛违规: {violation}"));
            let _ = db.record_signal(domain_id, "check_error", Some("证据门槛"), violation, seq);
        }
        emit_note(
            "build",
            "证据门槛未通过（本版不落库：标【锚定】的主张必须带真抓过的来源）",
        );
        return BuildOutcome::Rejected {
            kind: "证据门槛",
            reasons: violations,
        };
    }

    match db.insert_graph_with_fetch(domain_id, &spec, "gen", fetched) {
        Ok(g) => {
            emit_note(
                "build",
                format!(
                    "结构校验通过；落库：节点 {} / 边 {} / 来源 {}（其中 {} 条带抓取指纹）/ 节点↔来源 {} / 术语 {} / 术语前置 {} / 路径记录 {}",
                    g.node_count, g.edge_count, g.source_count, g.fetched_source_count,
                    g.link_count, g.term_count, g.prereq_count, g.path_entry_count
                ),
            );
            // 教材模式：阅读序实体化成前序（章 1 → 其节 → 章 2）。
            // 失败不回滚已落图谱：教学仍能按生成顺序走，但缺口要留痕。
            if primary_fingerprint.is_some() {
                let labels = crate::graph::preorder_labels(&spec);
                if let Err(error) = db.apply_preorder(domain_id, &labels) {
                    emit_note(
                        "build",
                        format!("教材前序写入失败（本版仍已落库）: {error}"),
                    );
                    let seq = Some(event_seq);
                    let _ =
                        db.record_signal(domain_id, "check_error", Some("教材前序"), &error, seq);
                }
            }
            // 岔路记录 → behavior_signal
            for entry in &spec.path_entries {
                if entry.kind == "digression" {
                    let _ =
                        db.record_signal(domain_id, "digression", Some("路径"), &entry.note, None);
                }
            }
            BuildOutcome::Inserted(g)
        }
        Err(e) => {
            emit_note("build", format!("落库失败: {e}"));
            BuildOutcome::Failed
        }
    }
}

/// 证据门槛的取数：本轮抓取台账 ∪ 本领域历史已抓来源（续跑/复跑仍算抓过）
/// + 用户提供的参考资料指纹（本地资料没有 URL，按内容指纹核验）。
fn check_evidence_gate(
    db: &StateDb,
    domain_id: &str,
    spec: &crate::graph::GraphSpec,
    fetched: &[FetchRecord],
) -> Vec<String> {
    let mut urls: HashSet<String> = fetched.iter().flat_map(|record| record.keys()).collect();
    match db.fetched_source_urls(domain_id) {
        Ok(known) => urls.extend(known),
        Err(error) => emit_note(
            "build",
            format!("读历史已抓来源失败（按未抓处理）: {error}"),
        ),
    }
    let user_hashes = db.user_source_hashes(domain_id).unwrap_or_default();
    evidence_gate(spec, &urls, &user_hashes)
}

/// 轮末沉淀：卡片落库 + 门槛拒收留痕 + 用户标记信号。返回落下的卡片数。
///
/// 拒收留痕不是可选项：判据不只在落下的卡上可见，**被拦的尝试同样要可见**——
/// 否则事后分不清模型是「没想落」还是「想落被拦」。
pub(super) fn flush_cards_and_signals(
    db: &StateDb,
    domain_id: &str,
    store: &CardStore,
    label_ids: Option<&HashMap<String, String>>,
    db_path: &Path,
) -> Result<usize, cos::AppError> {
    let empty = HashMap::new();
    let label_ids = label_ids.unwrap_or(&empty);
    let flush = db
        .flush_cards(domain_id, &store.list(), label_ids)
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "学习状态落库完成：卡片 {} 张 → {}",
            flush.inserted,
            db_path.display()
        ),
    );

    for c in store.list() {
        if c.reason == "用户标记" {
            let _ = db.record_signal(domain_id, "user_mark", Some("落卡"), &c.concept, None);
        }
    }
    let rejections = store.rejections();
    for r in &rejections {
        let _ = db.record_signal(
            domain_id,
            "check_error",
            Some("落卡门槛"),
            &format!("{} — {}（{}）", r.concept, r.detail, r.code),
            None,
        );
    }
    if !rejections.is_empty() {
        emit_note(
            "assemble",
            format!("落卡门槛拒收 {} 次（已逐条记为行为信号）", rejections.len()),
        );
    }
    // 库级去重（跨轮重复落卡）：工具层查重只管本轮内存，这里被唯一索引拦下的同样要留痕
    for concept in &flush.skipped {
        let _ = db.record_signal(
            domain_id,
            "check_error",
            Some("落卡门槛"),
            &format!("{concept} — 库内已有同概念活跃卡（库级去重，未重复落卡）"),
            None,
        );
    }
    if !flush.skipped.is_empty() {
        emit_note(
            "assemble",
            format!(
                "库级去重跳过 {} 张重复卡（已逐条记为行为信号）",
                flush.skipped.len()
            ),
        );
    }
    Ok(flush.inserted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests_fixture::sample_spec;

    fn record(url: &str) -> FetchRecord {
        FetchRecord {
            requested: url.to_string(),
            url: url.to_string(),
            title: "官方 Tutorial".to_string(),
            content_hash: "hash-1".to_string(),
            snippet: "目录…".to_string(),
            chars: 1200,
            truncated: false,
        }
    }

    /// 证据门槛取数：本轮台账 ∪ 领域历史已抓；两条路任一命中即放行。
    #[test]
    fn gate_uses_run_ledger_and_db_history() {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("门槛域").unwrap();
        let spec = sample_spec(); // 节点「语言基础」标【锚定依据】+ 来源 S1（带网址）
        let url = "https://docs.python.org/3/tutorial/";

        let violations = check_evidence_gate(&db, &domain_id, &spec, &[]);
        assert_eq!(violations.len(), 1, "没抓过应拒: {violations:?}");
        assert!(violations[0].contains("锚定依据"), "{}", violations[0]);

        let fetched = vec![record(url)];
        assert!(
            check_evidence_gate(&db, &domain_id, &spec, &fetched).is_empty(),
            "本轮真抓过应放行"
        );

        // 历史已抓（库里 source 已带 fetched_at）：本轮台账为空也放行（续跑/复跑不误伤）。
        db.insert_graph_with_fetch(&domain_id, &spec, "gen", &fetched)
            .unwrap();
        assert!(
            check_evidence_gate(&db, &domain_id, &spec, &[]).is_empty(),
            "库史抓过应放行"
        );
    }
}
