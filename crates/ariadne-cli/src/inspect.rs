//! `inspect`：读侧查看学习状态库（概览 / 分布 / 节点树 / 卡片 / 信号）。
//!
//! 数据来自 `StateDb::snapshot`——与前端首屏共用同一份聚合，避免两端渲染口径漂移。

use std::collections::HashMap;
use std::path::Path;

use ariadne_pipeline::db::{MaterialRow, NodeRow, Snapshot, StateDb};

use super::InspectArgs;
use ariadne_pipeline::run::brief;

/// 打开状态库、解析领域、渲染（或输出 JSON）。
pub(super) fn run(args: InspectArgs) -> Result<(), cos::AppError> {
    let db_path = args.db.unwrap_or_else(|| {
        ariadne_pipeline::run::app_data_dir()
            .join("state.db")
            .display()
            .to_string()
    });
    let state_db = StateDb::open(Path::new(&db_path)).map_err(cos::AppError::Other)?;
    let domain_id = state_db
        .resolve_domain_id(args.domain.as_deref())
        .map_err(cos::AppError::Other)?
        .ok_or_else(|| {
            cos::AppError::Other(match &args.domain {
                Some(name) => format!("库中没有领域「{name}」"),
                None => "库中还没有任何领域".into(),
            })
        })?;
    let snap = state_db
        .snapshot(&domain_id)
        .map_err(cos::AppError::Other)?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&snap).unwrap_or_default()
        );
    } else {
        let course_dir = state_db.domain_course_dir(&domain_id).unwrap_or_default();
        let materials: HashMap<String, Vec<MaterialRow>> = snap
            .nodes
            .iter()
            .filter_map(|node| {
                state_db
                    .materials_of_node(&node.id)
                    .ok()
                    .filter(|rows| !rows.is_empty())
                    .map(|rows| (node.id.clone(), rows))
            })
            .collect();
        render(&db_path, &snap, course_dir.as_deref(), &materials);
    }
    Ok(())
}

/// 人类可读渲染。
fn render(
    db_path: &str,
    snap: &Snapshot,
    course_dir: Option<&str>,
    materials: &HashMap<String, Vec<MaterialRow>>,
) {
    println!("状态库: {db_path}");
    if let Some(name) = &snap.domain_name {
        println!("课程: {name}  ({})", snap.domain_id);
    }
    if let Some(dir) = course_dir {
        println!("课程目录: {dir}");
    }

    let o = &snap.overview;
    println!(
        "概览: domain={} node={} edge={} source={} node_source={} term={} term_prereq={} \
         path_state={} path_entry={} behavior_signal={} card={}",
        o.domain,
        o.node,
        o.edge,
        o.source,
        o.node_source,
        o.term,
        o.term_prereq,
        o.path_state,
        o.path_entry,
        o.behavior_signal,
        o.card
    );
    println!("落卡理由分布: {}", buckets(&snap.cards_by_reason));

    if !snap.sources.is_empty() {
        println!("来源 {} 条:", snap.sources.len());
        for s in &snap.sources {
            let url = s
                .url
                .as_deref()
                .map(|u| format!(" — {u}"))
                .unwrap_or_default();
            println!("  [{}] {}{url}", s.grade, s.title);
        }
    }

    if !snap.terms.is_empty() {
        let title_of: HashMap<&str, &str> = snap
            .sources
            .iter()
            .map(|s| (s.id.as_str(), s.title.as_str()))
            .collect();
        println!("术语 {} 条:", snap.terms.len());
        for t in snap.terms.iter().take(20) {
            let src = t
                .source_id
                .as_deref()
                .and_then(|id| title_of.get(id).copied())
                .map(|title| format!(" · 出处：{title}"))
                .unwrap_or_default();
            println!("  [{}] {}{src}", t.familiarity, t.term);
        }
    }

    println!("节点树:");
    print_tree(&snap.nodes, materials);

    if !snap.cards.is_empty() {
        println!("卡片 {} 张:", snap.cards.len());
        for c in &snap.cards {
            println!(
                "  [{} / {}] {} — {}",
                c.reason, c.origin, c.concept, c.one_line
            );
        }
    }

    if !snap.signals.is_empty() {
        let mut by_kind: std::collections::BTreeMap<&str, usize> =
            std::collections::BTreeMap::new();
        for s in &snap.signals {
            *by_kind.entry(s.kind.as_str()).or_default() += 1;
        }
        println!("行为信号 {} 条: {by_kind:?}", snap.signals.len());
        for s in snap.signals.iter().take(10) {
            println!(
                "  [{}] {} {}",
                s.kind,
                s.category.as_deref().unwrap_or("-"),
                brief(s.detail.as_deref().unwrap_or(""), 60)
            );
        }
    }
}

/// 分布渲染：`key=count key=count`。
fn buckets(list: &[ariadne_pipeline::db::Bucket]) -> String {
    if list.is_empty() {
        return "（空）".to_string();
    }
    list.iter()
        .map(|b| format!("{}={}", b.key, b.count))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 按 `parent_id` 打印呈现树（深度缩进）；节点有材料锚点时带一行。
fn print_tree(nodes: &[NodeRow], materials: &HashMap<String, Vec<MaterialRow>>) {
    let mut children: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        children
            .entry(n.parent_id.clone().unwrap_or_default())
            .or_default()
            .push(i);
    }
    fn walk(
        nodes: &[NodeRow],
        children: &HashMap<String, Vec<usize>>,
        materials: &HashMap<String, Vec<MaterialRow>>,
        key: &str,
        depth: usize,
    ) {
        if let Some(list) = children.get(key) {
            for &i in list {
                let n = &nodes[i];
                let indent = "  ".repeat(depth);
                println!(
                    "{indent}{}  [{} / {} / {}]",
                    n.label, n.scope, n.lifecycle, n.evidence_grade
                );
                if let Some(rows) = materials.get(&n.id) {
                    for row in rows {
                        let locator = row.locator.as_deref().unwrap_or("未标定位");
                        let path = row.path.as_deref().unwrap_or("（无正文路径）");
                        println!(
                            "{indent}  材料: [{}] {}（{}） → {path}",
                            row.grade, row.title, locator
                        );
                    }
                }
                walk(nodes, children, materials, &n.id, depth + 1);
            }
        }
    }
    walk(nodes, &children, materials, "", 0);
}
