//! 工具层结构校验器（验收硬标准）。
//!
//! 门槛在这里，不在提示词——校验不过就整块拒收，不落库。
//!
//! 分层原则：**只拒「写了但写错」，不拒「没写」**。新增的可选字段
//! （来源、术语前置、路径记录）为空时一律放行，避免新契约把已跑通的管线卡死。

use std::collections::{HashMap, HashSet};

use super::types::{
    GraphSpec, EDGE_KINDS, EVIDENCE_GRADES, MAX_DEPTH, PATH_ENTRY_KINDS, SOURCE_GRADES,
};

/// 结构校验的限制。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphLimits {
    /// 一级分支数范围；`None` = 不校验（用户框架 / 修订已有图）。
    pub branch_range: Option<(usize, usize)>,
}

impl Default for GraphLimits {
    fn default() -> Self {
        Self {
            branch_range: Some((5, 8)),
        }
    }
}

impl GraphLimits {
    /// 用户参与过框架的领域：分支数由用户决定，不套生成期的 5–8。
    pub fn user_shaped() -> Self {
        Self { branch_range: None }
    }
}

/// 结构校验（验收硬标准）：返回违规清单，空 = 通过。
pub fn validate(spec: &GraphSpec) -> Vec<String> {
    validate_with(spec, GraphLimits::default())
}

/// 带限制的结构校验；`branch_range=None` 时不校验一级分支数。
pub fn validate_with(spec: &GraphSpec, limits: GraphLimits) -> Vec<String> {
    let mut v = Vec::new();
    let parent_of = parent_index(spec);

    check_nodes(spec, &mut v);
    let branch_count = check_tree(spec, &parent_of, &mut v);
    if let Some((min, max)) = limits.branch_range {
        if !(min..=max).contains(&branch_count) {
            v.push(format!(
                "一级分支数 {branch_count} 越界（要求 {min}–{max}）"
            ));
        }
    }
    check_edges(spec, &parent_of, &mut v);
    let source_ids = check_sources(spec, &mut v);
    check_node_sources(spec, &source_ids, &mut v);
    check_terms(spec, &source_ids, &mut v);
    check_path_entries(spec, &parent_of, &mut v);

    v
}

/// 节点 id → 父 id 索引。
fn parent_index(spec: &GraphSpec) -> HashMap<&str, Option<&str>> {
    spec.nodes
        .iter()
        .map(|x| (x.id.as_str(), x.parent.as_deref()))
        .collect()
}

/// id 唯一性、依据等级词表。
///
/// **节点总数不设硬限**（2026-11-12 用户定）：规模由内容决定。原先的 20–40
/// 会让模型每次把 40 当目标写到顶；结构约束（单根 / 5–8 个一级分支 / 深度）
/// 仍在别处生效，够兜住跑飞。
fn check_nodes(spec: &GraphSpec, v: &mut Vec<String>) {
    let mut ids = HashSet::new();
    let mut labels = HashSet::new();
    for node in &spec.nodes {
        if !ids.insert(node.id.clone()) {
            v.push(format!("节点 id 重复: {}", node.id));
        }
        if !labels.insert(node.label.clone()) {
            v.push(format!(
                "节点名重复: {}（节点名是卡片 / 术语 / 待补的锚点键，必须唯一）",
                node.label
            ));
        }
        if !EVIDENCE_GRADES.contains(&node.evidence.as_str()) {
            v.push(format!(
                "节点 {} 依据等级非法: {}（词表 {:?}）",
                node.id, node.evidence, EVIDENCE_GRADES
            ));
        }
    }
}

/// 树结构：单根、父可解析、无环、深度重算；返回一级分支数。
fn check_tree(
    spec: &GraphSpec,
    parent_of: &HashMap<&str, Option<&str>>,
    v: &mut Vec<String>,
) -> usize {
    let mut roots = 0;
    for node in &spec.nodes {
        match node.parent.as_deref() {
            None => roots += 1,
            Some(p) => {
                if !parent_of.contains_key(p) {
                    v.push(format!("节点 {} 的父 {} 不存在", node.id, p));
                }
            }
        }
    }
    if roots != 1 {
        v.push(format!("根节点数 = {roots}（要求恰好 1）"));
    }

    let mut branch_count = 0;
    for node in &spec.nodes {
        let mut depth = 1u32;
        let mut cur = node.parent.as_deref();
        let mut guard = 0;
        while let Some(p) = cur {
            depth += 1;
            guard += 1;
            if guard > spec.nodes.len() {
                v.push(format!("节点 {} 父链存在环", node.id));
                break;
            }
            cur = parent_of.get(p).copied().flatten();
        }
        if depth == 2 {
            branch_count += 1;
        }
        if depth > MAX_DEPTH {
            v.push(format!("节点 {} 重算深度 {} > {MAX_DEPTH}", node.id, depth));
        }
        if let Some(d) = node.depth {
            if d != depth {
                v.push(format!(
                    "节点 {} 声明深度 {} ≠ 重算深度 {}",
                    node.id, d, depth
                ));
            }
        }
    }
    branch_count
}

/// 边：端点存在、无自环、无重复、无环（DAG）。
fn check_edges(spec: &GraphSpec, parent_of: &HashMap<&str, Option<&str>>, v: &mut Vec<String>) {
    let mut seen = HashSet::new();
    for e in &spec.edges {
        // 词表必须与 schema 的 CHECK 对齐：否则校验通过、落库事务失败，
        // 这条错误会落进不可打回的 BuildOutcome::Failed。
        if !EDGE_KINDS.contains(&e.kind.as_str()) {
            v.push(format!(
                "边 {} → {} 的类型非法: {}（词表 {:?}）",
                e.pre, e.suc, e.kind, EDGE_KINDS
            ));
        }
        if !parent_of.contains_key(e.pre.as_str()) {
            v.push(format!("边前置 {} 不在节点表", e.pre));
        }
        if !parent_of.contains_key(e.suc.as_str()) {
            v.push(format!("边后继 {} 不在节点表", e.suc));
        }
        if e.pre == e.suc {
            v.push(format!("自环边: {}", e.pre));
        }
        if !seen.insert((e.pre.clone(), e.suc.clone(), e.kind.clone())) {
            v.push(format!("重复边: {} → {}", e.pre, e.suc));
        }
    }
    if has_cycle(spec) {
        v.push("前置边存在环（prereq 必须是 DAG；related 是横向关联，允许成环）".to_string());
    }
}

/// 来源：等级词表、指纹必填、id 唯一；返回已登记的来源 id 集合。
fn check_sources<'a>(spec: &'a GraphSpec, v: &mut Vec<String>) -> HashSet<&'a str> {
    let mut source_ids = HashSet::new();
    for s in &spec.sources {
        if !source_ids.insert(s.id.as_str()) {
            v.push(format!("来源 id 重复: {}", s.id));
        }
        if !SOURCE_GRADES.contains(&s.grade.as_str()) {
            v.push(format!(
                "来源 {} 等级非法: {}（词表 {:?}）",
                s.id, s.grade, SOURCE_GRADES
            ));
        }
        if s.fingerprint.trim().is_empty() {
            v.push(format!("来源 {} 缺指纹（回溯需要）", s.id));
        }
    }
    source_ids
}

/// 节点 → 来源引用可解析。
fn check_node_sources(spec: &GraphSpec, source_ids: &HashSet<&str>, v: &mut Vec<String>) {
    for node in &spec.nodes {
        for r in &node.sources {
            if !source_ids.contains(r.id()) {
                v.push(format!("节点 {} 引用了不存在的来源 {}", node.id, r.id()));
            }
        }
    }
}

/// 术语：前置可解析、非自身；出处可解析。
fn check_terms(spec: &GraphSpec, source_ids: &HashSet<&str>, v: &mut Vec<String>) {
    let term_names: HashSet<&str> = spec.terms.iter().map(|t| t.term.as_str()).collect();
    for t in &spec.terms {
        for p in &t.prereqs {
            if p == &t.term {
                v.push(format!("术语 {} 的前置是自身", t.term));
            } else if !term_names.contains(p.as_str()) {
                v.push(format!("术语 {} 的前置 {} 不在术语表", t.term, p));
            }
        }
        if let Some(src) = &t.source {
            if !source_ids.contains(src.as_str()) {
                v.push(format!("术语 {} 的出处 {} 不在来源清单", t.term, src));
            }
        }
    }
}

/// 路径记录：类型词表 + 节点可解析。
fn check_path_entries(
    spec: &GraphSpec,
    parent_of: &HashMap<&str, Option<&str>>,
    v: &mut Vec<String>,
) {
    for e in &spec.path_entries {
        if !PATH_ENTRY_KINDS.contains(&e.kind.as_str()) {
            v.push(format!(
                "路径记录类型非法: {}（词表 {:?}）",
                e.kind, PATH_ENTRY_KINDS
            ));
        }
        if let Some(n) = e.node.as_deref() {
            if !parent_of.contains_key(n) {
                v.push(format!("路径记录引用了不存在的节点 {n}"));
            }
        }
    }
}

/// 前置边是否存在环（DFS 三色标记）。
///
/// 只对 `prereq` 建图：`related` 是横向关联（概念上无向），不参与前置 DAG，
/// 否则 A 相关 B、B 前置 A 这种正常组合会被误杀。
fn has_cycle(spec: &GraphSpec) -> bool {
    let mut succ: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in &spec.edges {
        if e.kind != "prereq" {
            continue;
        }
        succ.entry(e.pre.as_str()).or_default().push(e.suc.as_str());
    }
    fn dfs<'a>(
        node: &'a str,
        succ: &HashMap<&'a str, Vec<&'a str>>,
        visiting: &mut HashSet<&'a str>,
        done: &mut HashSet<&'a str>,
    ) -> bool {
        if done.contains(node) {
            return false;
        }
        if !visiting.insert(node) {
            return true;
        }
        for next in succ.get(node).map(Vec::as_slice).unwrap_or_default() {
            if dfs(next, succ, visiting, done) {
                return true;
            }
        }
        visiting.remove(node);
        done.insert(node);
        false
    }
    let mut visiting = HashSet::new();
    let mut done = HashSet::new();
    for node in spec.nodes.iter().map(|n| n.id.as_str()) {
        if dfs(node, &succ, &mut visiting, &mut done) {
            return true;
        }
    }
    false
}
