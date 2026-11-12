//! 图谱的阅读序（纯函数，可单测）。
//!
//! 默认模式的阅读序是「按深度、同深度按生成顺序」（广度优先，`db::write_graph`）。
//! 教材模式要的是**前序**：章 1 → 它的节 → 章 2 —— `sort_index` 按这个顺序实体化，
//! `list_nodes` 就跟着走（读侧不需要知道模式）。
//!
//! **课表另走一条**：`db::syllabus` 按父子树做前序取节，不依赖 `sort_index` 是否实体化；
//! 这样主题图（没有教材）也按「章 → 它的节」推进，而不会先讲完所有章再讲所有节。

use std::collections::HashMap;

use super::{GraphSpec, NodeSpec};

/// 按父子关系做前序：根 → 每棵子树（同级按 spec 里的出现顺序）。
///
/// 父链断裂的节点（校验器本应拒收）兜底追加到末尾，保证每个节点都有序号。
pub fn preorder_labels(spec: &GraphSpec) -> Vec<String> {
    let mut children: HashMap<Option<&str>, Vec<&NodeSpec>> = HashMap::new();
    for node in &spec.nodes {
        children
            .entry(node.parent.as_deref())
            .or_default()
            .push(node);
    }

    let mut out = Vec::with_capacity(spec.nodes.len());
    let mut seen = std::collections::HashSet::new();
    let mut stack: Vec<&NodeSpec> = Vec::new();
    if let Some(roots) = children.get(&None) {
        for root in roots.iter().rev() {
            stack.push(root);
        }
    }
    while let Some(node) = stack.pop() {
        if !seen.insert(node.id.as_str()) {
            continue;
        }
        out.push(node.label.clone());
        if let Some(kids) = children.get(&Some(node.id.as_str())) {
            for kid in kids.iter().rev() {
                stack.push(kid);
            }
        }
    }
    // 父链断裂 / 环的兜底：按 spec 顺序补上没走到的节点（校验器会另报违规）。
    for node in &spec.nodes {
        if seen.insert(node.id.as_str()) {
            out.push(node.label.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> GraphSpec {
        serde_json::from_str(
            r#"{"nodes":[
                 {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
                 {"id":"A","label":"章一","parent":"R","depth":2,"evidence":"属推断待验"},
                 {"id":"A1","label":"1.1","parent":"A","depth":3,"evidence":"属推断待验"},
                 {"id":"A2","label":"1.2","parent":"A","depth":3,"evidence":"属推断待验"},
                 {"id":"B","label":"章二","parent":"R","depth":2,"evidence":"属推断待验"},
                 {"id":"B1","label":"2.1","parent":"B","depth":3,"evidence":"属推断待验"}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn preorder_visits_a_chapter_before_the_next_chapter() {
        assert_eq!(
            preorder_labels(&spec()),
            vec!["根", "章一", "1.1", "1.2", "章二", "2.1"]
        );
    }

    #[test]
    fn orphan_nodes_are_appended_not_dropped() {
        let spec: GraphSpec = serde_json::from_str(
            r#"{"nodes":[
                 {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
                 {"id":"X","label":"孤儿","parent":"不存在","depth":2,"evidence":"属推断待验"}]}"#,
        )
        .unwrap();
        let labels = preorder_labels(&spec);
        assert_eq!(labels.len(), 2);
        assert!(labels.contains(&"孤儿".to_string()));
    }
}
