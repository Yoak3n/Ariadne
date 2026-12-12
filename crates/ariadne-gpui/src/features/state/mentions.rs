//! 资料抽屉的术语范围与提及投影（纯函数）。
//!
//! 术语可见性从「`term.node_id` 在选中子树」扩成两条：锚点在子树，**或**
//! 有提及落在子树。这样换个节也能看到「本节提到了哪些别处的术语」。
//! 提及同宿主只留一条（节点概述与规格字段共用节点名时只出一个 chip）。

use std::collections::HashSet;

use ariadne_pipeline::db::{TermMentionRow, TermRow};

/// 术语的锚点是否在选中子树里。
pub(super) fn anchored_in_scope(term: &TermRow, keep: Option<&HashSet<&str>>) -> bool {
    match keep {
        Some(keep) => term
            .node_id
            .as_deref()
            .is_some_and(|node_id| keep.contains(node_id)),
        None => true,
    }
}

/// 当前范围里要显示的术语：锚点在子树，或有提及落在子树。
pub(super) fn terms_in_scope<'a>(
    terms: &'a [TermRow],
    mentions: &[TermMentionRow],
    keep: Option<&HashSet<&str>>,
) -> Vec<&'a TermRow> {
    let Some(keep) = keep else {
        return terms.iter().collect();
    };
    let mentioned: HashSet<&str> = mentions
        .iter()
        .filter(|mention| {
            mention
                .node_id
                .as_deref()
                .is_some_and(|node_id| keep.contains(node_id))
        })
        .map(|mention| mention.term_id.as_str())
        .collect();
    terms
        .iter()
        .filter(|term| anchored_in_scope(term, Some(keep)) || mentioned.contains(term.id.as_str()))
        .collect()
}

/// 某个术语在当前范围内、除当前节点外的提及。
///
/// 同宿主去重：节点概述与规格字段都指向同一节时只留一条（取先到的字段）。
pub(super) fn mentions_for<'a>(
    term_id: &str,
    mentions: &'a [TermMentionRow],
    keep: Option<&HashSet<&str>>,
    current: Option<&str>,
) -> Vec<&'a TermMentionRow> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for mention in mentions.iter().filter(|m| m.term_id == term_id) {
        if let Some(keep) = keep {
            let Some(node_id) = mention.node_id.as_deref() else {
                continue;
            };
            if !keep.contains(node_id) {
                continue;
            }
        }
        if mention.node_id.as_deref() == current {
            continue;
        }
        let key = match mention.node_id.as_deref() {
            Some(node_id) => format!("node:{node_id}"),
            None => format!("card:{}", mention.host_id),
        };
        if !seen.insert(key) {
            continue;
        }
        out.push(mention);
    }
    out
}

/// chip 文案：卡片带「卡片《…》」，节点 / 规格直接写节点名。
pub(super) fn chip_label(mention: &TermMentionRow) -> String {
    if mention.host_kind == "card" {
        format!("卡片《{}》", mention.host_label)
    } else {
        mention.host_label.clone()
    }
}

/// chip 的悬停解释：面包屑 + 字段 + 命中短句。
pub(super) fn chip_tooltip(mention: &TermMentionRow, breadcrumb: Option<&str>) -> String {
    match breadcrumb {
        Some(path) => format!("{path} · {}：{}", mention.field, mention.snippet),
        None => format!("{}：{}", mention.field, mention.snippet),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(id: &str, node_id: Option<&str>) -> TermRow {
        TermRow {
            id: id.into(),
            term: id.into(),
            aliases: Vec::new(),
            definition: None,
            familiarity: "没见过".into(),
            node_id: node_id.map(str::to_string),
            source_id: None,
            prereqs: Vec::new(),
        }
    }

    fn mention(
        term_id: &str,
        kind: &str,
        host: &str,
        node: Option<&str>,
        field: &str,
    ) -> TermMentionRow {
        TermMentionRow {
            term_id: term_id.into(),
            term: term_id.into(),
            host_kind: kind.into(),
            host_id: host.into(),
            node_id: node.map(str::to_string),
            host_label: host.into(),
            field: field.into(),
            snippet: format!("{term_id} 出现在 {field}"),
        }
    }

    fn keep<'a>(ids: &'a [&'a str]) -> HashSet<&'a str> {
        ids.iter().copied().collect()
    }

    /// 锚点在范围内或有提及在范围内都可见；无锚点、无提及的术语不出现。
    #[test]
    fn scope_includes_anchored_and_mentioned_terms() {
        let terms = vec![
            term("anchored", Some("A")),
            term("mentioned", Some("X")),
            term("elsewhere", Some("Y")),
        ];
        let mentions = vec![mention("mentioned", "spec", "A", Some("A"), "学习目标")];
        let visible = terms_in_scope(&terms, &mentions, Some(&keep(&["A"])));
        let ids: Vec<&str> = visible.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["anchored", "mentioned"]);
    }

    /// 全部范围：所有术语都可见。
    #[test]
    fn all_scope_keeps_everything() {
        let terms = vec![term("a", Some("A")), term("b", None)];
        let visible = terms_in_scope(&terms, &[], None);
        assert_eq!(visible.len(), 2);
    }

    /// 同宿主去重：概述 + 规格都指向 A 时只留一个 chip，且当前节点被排除。
    #[test]
    fn mentions_dedupe_by_host_and_skip_current() {
        let mentions = vec![
            mention("t", "node", "B", Some("B"), "概述"),
            mention("t", "spec", "B", Some("B"), "学习目标"),
            mention("t", "spec", "A", Some("A"), "讲什么"),
            mention("t", "card", "c1", None, "一句话"),
        ];
        let out = mentions_for("t", &mentions, Some(&keep(&["A", "B"])), Some("A"));
        assert_eq!(out.len(), 1, "B 去重为一条；无锚点卡片在节范围排除");
        assert!(out.iter().all(|m| m.node_id.as_deref() == Some("B")));
    }

    /// 卡片 chip 带「卡片《…》」，工具提示带字段与短句。
    #[test]
    fn chip_label_and_tooltip() {
        let m = mention("t", "card", "c1", None, "一句话");
        assert_eq!(chip_label(&m), "卡片《c1》");
        assert!(chip_tooltip(&m, Some("第 2 章 · 标准库")).contains("一句话"));
        assert!(chip_tooltip(&m, Some("第 2 章 · 标准库")).contains("第 2 章"));
    }
}
