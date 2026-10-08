//! 费曼判定的落库（写侧，纯调用 `db` 层门槛，不碰 LLM）。
//!
//! 三件事，每件都可指认（不靠提示词自觉）：
//! 1. **缺的每一块** → `path_entry(kind=pending)`：用的还是线②那套待补机制，
//!    用户能在「待补」栏里看到并勾掉；同一条未解决待补不重复落（幂等）。
//! 2. **有缺 / 有错** → `behavior_signal(kind=check_error, category=费曼检查)`：
//!    「检查错哪类」正是这张表的职责；`event_seq` 指回检查事实源那一行。
//! 3. **讲清了** → 目标节点生命周期推进到 `已检查`（已经是 `已巩固` 的不动）。

use std::collections::{HashMap, HashSet};

use crate::db::StateDb;

use ariadne_agent::domain::Verdict;

/// 落库结果（编排层回给 CLI / 前端）。
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct PersistReport {
    /// 新落的待补条数。
    pub pending_created: usize,
    /// 因为已有同一条未解决待补而跳过的条数。
    pub pending_duplicate: usize,
    /// 落下的行为信号条数。
    pub signals: usize,
    /// 目标节点是否被推进到「已检查」。
    pub advanced: bool,
}

/// 把判定落进库；`target_id` = 目标节点行 id，`seq` = 检查事实源行号。
///
/// 库里的当前状态**现读**（节点表、待补表），不信调用方手里的快照——
/// 判定与落库之间可能隔着一次刷新，状态转换必须落在最新值上。
pub(super) fn persist(
    db: &StateDb,
    domain_id: &str,
    target_id: &str,
    verdict: &Verdict,
    seq: &str,
) -> Result<PersistReport, String> {
    let nodes = db.list_nodes(domain_id)?;
    let target = nodes
        .iter()
        .find(|n| n.id == target_id)
        .ok_or_else(|| format!("节点不在本领域（或已撤下）: {target_id}"))?;
    let mut report = PersistReport::default();
    let label_ids: HashMap<&str, &str> = nodes
        .iter()
        .map(|n| (n.label.as_str(), n.id.as_str()))
        .collect();

    // 1. 缺的每一块 → 待补项（同一条未解决的待补不重复落）
    let entries = db.list_path_entries(domain_id)?;
    let mut just_added: HashSet<(Option<String>, String)> = HashSet::new();
    for item in &verdict.missing {
        let node_id = label_ids.get(item.node.as_str()).map(|id| id.to_string());
        let note = format!("费曼检查缺：{}", item.why.trim());
        let key = (node_id.clone(), note.clone());
        if just_added.contains(&key) || covers_unresolved(&entries, node_id.as_deref(), &note) {
            report.pending_duplicate += 1;
            continue;
        }
        db.add_path_entry(domain_id, "pending", node_id.as_deref(), &note)?;
        just_added.insert(key);
        report.pending_created += 1;
    }

    // 2. 有缺 / 有错 → 行为信号（讲清了不记信号：那没有「错哪类」可言）
    if verdict.issue_count() > 0 {
        db.record_signal(
            domain_id,
            "check_error",
            Some("费曼检查"),
            &detail_of(target, verdict),
            Some(seq),
        )?;
        report.signals += 1;
    }

    // 3. 讲清了 → 生命周期推到「已检查」（已巩固的不动：那是更高一档）
    if verdict.passed() && matches!(target.lifecycle.as_str(), "待补" | "学习中") {
        db.set_node_lifecycle(&target.id, "已检查")?;
        report.advanced = true;
    }

    Ok(report)
}

/// 被门槛拒收的提交也留痕（与「落卡门槛」同一条审计口径）。
pub(super) fn record_rejections(
    db: &StateDb,
    domain_id: &str,
    rejections: &[String],
    seq: &str,
) -> Result<usize, String> {
    for rejection in rejections {
        db.record_signal(
            domain_id,
            "check_error",
            Some("费曼门槛"),
            &truncate(rejection, 200),
            Some(seq),
        )?;
    }
    Ok(rejections.len())
}

/// 已有同 `(node_id, note)` 的**未解决**待补项？
fn covers_unresolved(
    entries: &[crate::db::PathEntryRow],
    node_id: Option<&str>,
    note: &str,
) -> bool {
    entries.iter().any(|e| {
        e.resolved_at.is_none()
            && e.kind == "pending"
            && e.node_id.as_deref() == node_id
            && e.note.as_deref() == Some(note)
    })
}

/// 信号明细：判定 + 缺/错的数量与名字（人读的一行）。
fn detail_of(target: &crate::db::NodeRow, verdict: &Verdict) -> String {
    let missing: Vec<&str> = verdict.missing.iter().map(|m| m.node.as_str()).collect();
    let wrong: Vec<&str> = verdict.wrong.iter().map(|w| w.point.as_str()).collect();
    let mut detail = format!(
        "讲「{}」→ {}：缺 {} / 错 {}",
        target.label,
        verdict.verdict,
        verdict.missing.len(),
        verdict.wrong.len()
    );
    if !missing.is_empty() {
        detail.push_str(&format!("；缺：{}", missing.join("、")));
    }
    if !wrong.is_empty() {
        detail.push_str(&format!("；错：{}", truncate(&wrong.join("、"), 60)));
    }
    truncate(&detail, 200)
}

/// 截断（信号明细是给人的一行摘要，不是正文）。
fn truncate(text: &str, limit: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= limit {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(limit).collect::<String>())
    }
}
