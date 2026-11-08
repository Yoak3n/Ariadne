//! 轮末沉淀的落库件：卡（含支线章）、待补、术语，以及「标签 → 节点行 id」的解析。
//!
//! 从 `turn.rs` 拆出来（那个文件把「跑一轮」与「落什么东西」混在一起，超了软限）。
//! 工具层只收集、落库只在这里，每条都返回落下的条数——`ChatTurn` 的沉淀计数就是它们；
//! 纠正轮只落**新增段**（所以这里收 `&[...]` 切片而不是仓储），因此全是无状态的。

use std::collections::{HashMap, HashSet};

use ariadne_agent::domain::{CardRecord, PendingItem, TermNote};

use crate::db::{Snapshot, StateDb};

/// 本轮的卡统一盖上「落在哪条支线」的章（工具层不知道自己在哪条支线里跑）。
///
/// `None` = 主干 / 生成线。术语追问靠这一章回会话取完整回答，所以不能漏盖。
pub(super) fn stamped(cards: &[CardRecord], branch: Option<&str>) -> Vec<CardRecord> {
    let mut out = cards.to_vec();
    for card in &mut out {
        card.stamp_branch(branch);
    }
    out
}

/// 标签 → 节点行 id（工具只认标签，落库要行 id）。
///
/// 除精确标签外，**一并登记 `父/子` 形式的键**：实测模型会把 `anchor_node`
/// 写成路径（`语言核心/函数`），只按精确标签解析会让这些卡落成无锚点。
/// 图上确实没有的标签仍留 NULL——不猜。
pub(super) fn label_index(snap: &Snapshot) -> HashMap<String, String> {
    let mut index: HashMap<String, String> = snap
        .nodes
        .iter()
        .map(|n| (n.label.clone(), n.id.clone()))
        .collect();
    for node in &snap.nodes {
        let Some(parent) = node
            .parent_id
            .as_deref()
            .and_then(|pid| snap.nodes.iter().find(|n| n.id == pid))
        else {
            continue;
        };
        index.insert(format!("{}/{}", parent.label, node.label), node.id.clone());
    }
    index
}

/// 把待补项落进 `path_entry`；返回**新增**条数（收 `&[PendingItem]`：纠正轮只落新增段）。
///
/// 未解决的同类记录（kind + 节点 + 说明完全一致）跳过：失败重试会重跑同一轮的开讲，
/// 上一轮已经落过的待补不该再插一条。已解决的仍可再提（问题真的又出现了）。
pub(super) fn flush_pending(
    db: &StateDb,
    domain_id: &str,
    pending: &[PendingItem],
    label_ids: &HashMap<String, String>,
) -> Result<usize, String> {
    let mut seen: HashSet<(String, Option<String>, Option<String>)> = db
        .list_path_entries(domain_id)?
        .into_iter()
        .filter(|entry| entry.resolved_at.is_none())
        .map(|entry| (entry.kind, entry.node_id, entry.note))
        .collect();
    let mut n = 0;
    for item in pending {
        let node_row = item.node.as_deref().and_then(|l| label_ids.get(l).cloned());
        if !seen.insert((item.kind.clone(), node_row.clone(), Some(item.note.clone()))) {
            continue;
        }
        db.add_path_entry(domain_id, &item.kind, node_row.as_deref(), &item.note)?;
        n += 1;
    }
    Ok(n)
}

/// 把术语更新落进 `term` 表（登记新词 / 升级等级 / 补一句话解释）；返回落下的条数。
///
/// 术语按名字 upsert：图里已有的词升等级，图里没有的词（聊出来的）当场登记。
/// 收 `&[TermNote]`：纠正轮只落新增段。
pub(super) fn flush_terms(
    db: &StateDb,
    domain_id: &str,
    terms: &[TermNote],
) -> Result<usize, String> {
    let mut n = 0;
    for note in terms {
        db.upsert_term(
            domain_id,
            &note.term,
            &note.familiarity,
            note.definition.as_deref(),
        )?;
        n += 1;
    }
    Ok(n)
}

/// 截断到 `limit` 字（超出加省略号）；行为信号的 detail 用它。
pub(super) fn truncate(text: &str, limit: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= limit {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(limit).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 失败重试会重跑同一轮：上一轮已落的未解决待补不再重复插入。
    #[test]
    fn flush_pending_skips_unresolved_duplicates() {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("Python").unwrap();
        let items = vec![PendingItem {
            kind: "pending".into(),
            node: None,
            note: "补一下锁序".into(),
        }];
        let labels = HashMap::new();

        assert_eq!(flush_pending(&db, &domain_id, &items, &labels).unwrap(), 1);
        assert_eq!(
            flush_pending(&db, &domain_id, &items, &labels).unwrap(),
            0,
            "未解决的同一项不重复落"
        );
    }
}
