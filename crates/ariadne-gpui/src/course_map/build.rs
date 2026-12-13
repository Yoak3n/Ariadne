//! 快照 → 两级地图的构建器：分组、前置过滤、章间来源。

use std::collections::{HashMap, HashSet};

use ariadne_pipeline::db::{EdgeRow, NodeRow};

use super::links::{make_prereqs, make_related, related_by_node};
use super::{Chapter, CourseMap, Item, Section, StatusCounts};

impl CourseMap {
    pub fn build(nodes: &[NodeRow], edges: &[EdgeRow], current: Option<&str>) -> Self {
        let mut by_id: HashMap<&str, &NodeRow> = HashMap::with_capacity(nodes.len());
        for node in nodes {
            by_id.entry(node.id.as_str()).or_insert(node);
        }

        // parent_id → 孩子表；挂不上的（父已删/环）当根。孩子顺序 = 快照阅读序。
        let mut children_of: HashMap<&str, Vec<&NodeRow>> = HashMap::new();
        let mut roots: Vec<&NodeRow> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for node in nodes {
            if !seen.insert(node.id.as_str()) {
                continue;
            }
            match node.parent_id.as_deref().and_then(|p| by_id.get(p)) {
                Some(_) => children_of
                    .entry(node.parent_id.as_deref().unwrap())
                    .or_default()
                    .push(node),
                None => roots.push(node),
            }
        }

        // 正常只有 1 个课程根：根的孩子是章。多根/根下无子时降级：
        // 每个根自己当一章，它的孩子当节。
        let mut chapter_nodes: Vec<&NodeRow> = match roots.as_slice() {
            [root] => children_of
                .get(root.id.as_str())
                .cloned()
                .unwrap_or_default(),
            _ => roots.clone(),
        };
        if chapter_nodes.is_empty() {
            chapter_nodes = roots.clone();
        }

        let mut prev_sibling: HashMap<&str, &str> = HashMap::new();
        for kids in children_of.values() {
            for pair in kids.windows(2) {
                prev_sibling.insert(pair[1].id.as_str(), pair[0].id.as_str());
            }
        }

        // 每个节点属于哪一章（章节点自己也算）。
        let mut chapter_of: HashMap<&str, usize> = HashMap::new();
        for (idx, chapter) in chapter_nodes.iter().enumerate() {
            chapter_of.insert(chapter.id.as_str(), idx);
            let mut stack = vec![chapter.id.as_str()];
            while let Some(id) = stack.pop() {
                let Some(kids) = children_of.get(id) else {
                    continue;
                };
                for kid in kids {
                    if chapter_of.insert(kid.id.as_str(), idx).is_none() {
                        stack.push(kid.id.as_str());
                    }
                }
            }
        }

        let mut incoming: HashMap<&str, Vec<&EdgeRow>> = HashMap::new();
        let mut prereq_total = 0usize;
        for edge in edges.iter().filter(|e| e.kind == "prereq") {
            prereq_total += 1;
            incoming.entry(edge.suc_id.as_str()).or_default().push(edge);
        }
        let related_edges = related_by_node(edges);

        let mut chapters = Vec::with_capacity(chapter_nodes.len());
        let mut paths: HashMap<String, String> = HashMap::new();
        let mut children: HashMap<String, Vec<String>> = HashMap::new();
        for (id, kids) in &children_of {
            children.insert(id.to_string(), kids.iter().map(|k| k.id.clone()).collect());
        }
        if let [root] = roots.as_slice() {
            paths.insert(root.id.clone(), root.label.clone());
        }

        for (idx, chapter_node) in chapter_nodes.iter().enumerate() {
            let order = idx + 1;
            let chapter_path = format!("第 {order} 章 · {}", chapter_node.label);
            paths.insert(chapter_node.id.clone(), chapter_path.clone());

            let current_in_chapter = current
                .and_then(|c| chapter_of.get(c).copied())
                .map(|ci| ci == idx)
                .unwrap_or(false);

            let mut sections = Vec::new();
            let mut counts = StatusCounts::default();
            let mut cross_from: Vec<usize> = Vec::new();

            for section_node in children_of
                .get(chapter_node.id.as_str())
                .cloned()
                .unwrap_or_default()
            {
                let prereqs = make_prereqs(
                    section_node,
                    idx,
                    prev_sibling.get(section_node.id.as_str()).copied(),
                    &by_id,
                    &chapter_of,
                    &chapter_nodes,
                    &incoming,
                );
                let related = make_related(
                    section_node,
                    idx,
                    &by_id,
                    &chapter_of,
                    &chapter_nodes,
                    &related_edges,
                );
                for prereq in &prereqs {
                    if let Some(source) = prereq.chapter_order {
                        if source != order && !cross_from.contains(&source) {
                            cross_from.push(source);
                        }
                    }
                }
                counts.add(&section_node.lifecycle);

                let section_path = format!("{chapter_path} / {}", section_node.label);
                paths.insert(section_node.id.clone(), section_path.clone());

                let mut items = Vec::new();
                collect_items(
                    section_node,
                    idx,
                    &section_path,
                    current,
                    &by_id,
                    &chapter_of,
                    &chapter_nodes,
                    &incoming,
                    &related_edges,
                    &prev_sibling,
                    &children_of,
                    &mut items,
                    &mut counts,
                    &mut cross_from,
                    &mut paths,
                );

                sections.push(Section {
                    id: section_node.id.clone(),
                    label: section_node.label.clone(),
                    lifecycle: section_node.lifecycle.clone(),
                    current: current == Some(section_node.id.as_str()),
                    items,
                    prereqs,
                    related,
                });
            }

            cross_from.sort_unstable();
            let related = make_related(
                chapter_node,
                idx,
                &by_id,
                &chapter_of,
                &chapter_nodes,
                &related_edges,
            );
            chapters.push(Chapter {
                id: chapter_node.id.clone(),
                label: chapter_node.label.clone(),
                order,
                sections,
                counts,
                current: current_in_chapter,
                cross_from,
                related,
            });
        }

        Self {
            chapters,
            prereq_total,
            current: current.map(str::to_string),
            paths,
            chapter_of: chapter_of
                .into_iter()
                .map(|(id, idx)| (id.to_string(), idx))
                .collect(),
            children,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_items(
    section_node: &NodeRow,
    chapter_idx: usize,
    section_path: &str,
    current: Option<&str>,
    by_id: &HashMap<&str, &NodeRow>,
    chapter_of: &HashMap<&str, usize>,
    chapter_nodes: &[&NodeRow],
    incoming: &HashMap<&str, Vec<&EdgeRow>>,
    related_edges: &HashMap<&str, Vec<&EdgeRow>>,
    prev_sibling: &HashMap<&str, &str>,
    children_of: &HashMap<&str, Vec<&NodeRow>>,
    out: &mut Vec<Item>,
    counts: &mut StatusCounts,
    cross_from: &mut Vec<usize>,
    paths: &mut HashMap<String, String>,
) {
    let mut seen = HashSet::new();
    let mut stack: Vec<&NodeRow> = children_of
        .get(section_node.id.as_str())
        .cloned()
        .unwrap_or_default();
    stack.reverse();
    while let Some(node) = stack.pop() {
        if !seen.insert(node.id.as_str()) {
            continue;
        }
        let prereqs = make_prereqs(
            node,
            chapter_idx,
            prev_sibling.get(node.id.as_str()).copied(),
            by_id,
            chapter_of,
            chapter_nodes,
            incoming,
        );
        let related = make_related(
            node,
            chapter_idx,
            by_id,
            chapter_of,
            chapter_nodes,
            related_edges,
        );
        for prereq in &prereqs {
            if let Some(source) = prereq.chapter_order {
                if source != chapter_idx + 1 && !cross_from.contains(&source) {
                    cross_from.push(source);
                }
            }
        }
        counts.add(&node.lifecycle);
        let item_path = format!("{section_path} / {}", node.label);
        paths.insert(node.id.clone(), item_path);
        out.push(Item {
            id: node.id.clone(),
            label: node.label.clone(),
            lifecycle: node.lifecycle.clone(),
            current: current == Some(node.id.as_str()),
            depth: node.depth,
            prereqs,
            related,
        });

        let kids = children_of
            .get(node.id.as_str())
            .cloned()
            .unwrap_or_default();
        stack.extend(kids.into_iter().rev());
    }
}
