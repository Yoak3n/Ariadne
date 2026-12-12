//! 课程地图的边投影：前置（prereq）与横向关联（related）。
//!
//! 纯函数：输入节点 / 边与章索引，输出可直接渲染的 [`Link`]。
//! 前置保留原有过滤（同章紧邻上一节不标、祖先不标）；related 在两端都挂，
//! 跳过自环与祖先，但**不**跳过相邻兄弟——横向关系恰恰常发生在相邻节之间。

use std::collections::{HashMap, HashSet};

use ariadne_pipeline::db::{EdgeRow, NodeRow};

use super::{is_ancestor, Link};

/// 前置投影：只取指进 `node` 的 prereq，过滤「顺序已经说明」与祖先。
pub(super) fn make_prereqs(
    node: &NodeRow,
    chapter_idx: usize,
    prev_id: Option<&str>,
    by_id: &HashMap<&str, &NodeRow>,
    chapter_of: &HashMap<&str, usize>,
    chapter_nodes: &[&NodeRow],
    incoming: &HashMap<&str, Vec<&EdgeRow>>,
) -> Vec<Link> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for edge in incoming.get(node.id.as_str()).into_iter().flatten() {
        let pre_id = edge.pre_id.as_str();
        if pre_id == node.id.as_str() {
            continue;
        }
        // 同章紧挨着的上一节：顺序本身已经说明，不再标注。
        if Some(pre_id) == prev_id {
            continue;
        }
        let Some(pre) = by_id.get(pre_id) else {
            continue;
        };
        // 父/祖先（章节点、课程根）不当前置标注；跨章的章节点不是祖先，会保留。
        if is_ancestor(pre, node, by_id) {
            continue;
        }
        if !seen.insert(pre_id.to_string()) {
            continue;
        }
        out.push(link_of(
            pre,
            chapter_idx,
            chapter_of,
            chapter_nodes,
            edge.note.clone(),
        ));
    }
    out
}

/// related 边按节点两端挂载（同一条边会出现在两端）。
pub(super) fn related_by_node(edges: &[EdgeRow]) -> HashMap<&str, Vec<&EdgeRow>> {
    let mut map: HashMap<&str, Vec<&EdgeRow>> = HashMap::new();
    for edge in edges.iter().filter(|edge| edge.kind == "related") {
        map.entry(edge.pre_id.as_str()).or_default().push(edge);
        map.entry(edge.suc_id.as_str()).or_default().push(edge);
    }
    map
}

/// 横向关联投影：对端可能是章、节或条目；跳过自环、祖先，重复边按 peer 去重。
pub(super) fn make_related(
    node: &NodeRow,
    chapter_idx: usize,
    by_id: &HashMap<&str, &NodeRow>,
    chapter_of: &HashMap<&str, usize>,
    chapter_nodes: &[&NodeRow],
    related: &HashMap<&str, Vec<&EdgeRow>>,
) -> Vec<Link> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for edge in related.get(node.id.as_str()).into_iter().flatten() {
        let peer_id = if edge.pre_id == node.id {
            edge.suc_id.as_str()
        } else {
            edge.pre_id.as_str()
        };
        if peer_id == node.id.as_str() {
            continue;
        }
        let Some(peer) = by_id.get(peer_id) else {
            continue;
        };
        if is_ancestor(peer, node, by_id) {
            continue;
        }
        if !seen.insert(peer_id.to_string()) {
            continue;
        }
        out.push(link_of(
            peer,
            chapter_idx,
            chapter_of,
            chapter_nodes,
            edge.note.clone(),
        ));
    }
    out
}

fn link_of(
    peer: &NodeRow,
    chapter_idx: usize,
    chapter_of: &HashMap<&str, usize>,
    chapter_nodes: &[&NodeRow],
    note: Option<String>,
) -> Link {
    let peer_chapter = chapter_of.get(peer.id.as_str()).copied();
    let external = peer_chapter != Some(chapter_idx);
    let chapter_order = peer_chapter.map(|idx| idx + 1);
    let chapter_label = peer_chapter
        .and_then(|idx| chapter_nodes.get(idx))
        .map(|chapter| chapter.label.clone());
    Link {
        id: peer.id.clone(),
        label: peer.label.clone(),
        chapter_order,
        chapter_label,
        external,
        note,
    }
}
