//! 线① 的「构建」出口与轮末沉淀：图谱 JSON → 校验 → 落库，卡片与行为信号。
//!
//! 从 `cli/generate_build.rs` 搬到线① 领域模块。这里的硬约束只有一条：
//! **校验不过整块拒收**——违规逐条记成行为信号，但图谱不进库。

use std::collections::HashMap;
use std::path::Path;

use ariadne_agent::domain::{CardStore, FetchRecord};

use crate::db::{GraphInsert, StateDb};
use crate::graph::{parse_graph, validate};
use crate::output::{emit_note, session_seq};

/// 构建阶段：图谱 JSON → 工具层结构校验 → 落库（不合规拒收）。
///
/// `fetched` 是本轮**抓取台账**（`fetch_source` 抓过的页）：落库时用它给 `source`
/// 盖上 `content_hash` / `snippet` / `fetched_at`——模型凭记忆写的 URL 这三列为空，
/// 二者一眼可辨（空**不是**拒收条件）。
pub(super) fn handle_build(
    db: &StateDb,
    domain_id: &str,
    reply: &str,
    session_path: &str,
    fetched: &[FetchRecord],
) -> Option<GraphInsert> {
    let spec = match parse_graph(reply) {
        Ok(spec) => spec,
        Err(e) => {
            emit_note("build", format!("图谱 JSON 解析失败（不落库）: {e}"));
            return None;
        }
    };

    let violations = validate(&spec);
    if !violations.is_empty() {
        // 结构校验违规 → behavior_signal（检查错哪类）
        let seq = session_seq(session_path);
        for violation in &violations {
            emit_note("build", format!("结构校验违规: {violation}"));
            let _ = db.record_signal(
                domain_id,
                "check_error",
                Some("结构校验"),
                violation,
                seq.as_deref(),
            );
        }
        emit_note("build", "结构校验未通过，本 run 图谱不落库");
        return None;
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
            // 岔路记录 → behavior_signal
            for entry in &spec.path_entries {
                if entry.kind == "digression" {
                    let _ =
                        db.record_signal(domain_id, "digression", Some("路径"), &entry.note, None);
                }
            }
            Some(g)
        }
        Err(e) => {
            emit_note("build", format!("落库失败: {e}"));
            None
        }
    }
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
    let card_count = db
        .flush_cards(domain_id, &store.list(), label_ids)
        .map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "学习状态落库完成：卡片 {card_count} 张 → {}",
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
    Ok(card_count)
}
