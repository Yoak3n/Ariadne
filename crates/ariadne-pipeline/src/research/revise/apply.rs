//! 修订方案的干跑 / 落库：整图校验 + 备份 + 事务。
//!
//! 顺序很重要：先算改动前的违规清单，应用后再算一次，**只拒新增违规**——
//! 老图如果本来就有一处历史违规，不该让这次修订背锅。
//! 干跑走同一个事务，最后 rollback；真正应用才 commit，并在写前落一份
//! nodes / edges / chapter_specs 的 JSON 备份（规格是覆盖写，没有版本历史）。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ariadne_agent::domain::{
    normalize_url, CourseRevisionSubmission, NewNode, SourceRefSubmission,
};
use rusqlite::{params, Connection};
use serde::Serialize;

use super::apply_support::{
    chapter_spec, placement_before, resolve, structural_spec, write_backup,
};
use crate::db::{
    insert_edge_on, insert_node_on, move_sibling_before_on, node_depth_on, rename_node_on,
    reparent_node_on, resolve_node_on, retire_node_on, transaction, upsert_chapter_spec_on,
    SourceRow, StateDb,
};
use crate::graph;
use crate::research::spec::validate_spec_against_db;

/// 干跑报告：方案能不能应用、会碰到哪些上限。
#[derive(Debug, Clone, Serialize)]
pub struct DryRunReport {
    /// 没有新增违规 = 可应用。
    pub ok: bool,
    /// 本次改动引入的新违规（阻塞）。
    pub violations: Vec<String>,
    /// 应用前就存在的违规 / 覆盖缺口（不阻塞，但要让用户看到）。
    pub warnings: Vec<String>,
    /// 应用后仍没有分章规格的节点数。
    pub missing_specs: usize,
    /// 应用后的节点总数。
    pub node_count: usize,
    /// 应用后的一级分支数。
    pub branch_count: usize,
}

/// 已应用（或干跑时计划应用）的改动计数。
#[derive(Debug, Clone, Serialize)]
pub struct RevisionApplied {
    /// 新增节点数。
    pub added: usize,
    /// 移动 / 重排节点数。
    pub moved: usize,
    /// 改名数。
    pub renamed: usize,
    /// 撤下节点数。
    pub retired: usize,
    /// 实际新增的边数（重复边不算）。
    pub edges: usize,
    /// 写入的分章规格数。
    pub specs: usize,
    /// 修订后的建议起点（行 id）；重开课程时用。
    pub start_node_id: Option<String>,
    /// 应用前就有的违规 / 覆盖缺口。
    pub warnings: Vec<String>,
    /// 应用后仍没有分章规格的节点数。
    pub missing_specs: usize,
    /// 写前备份文件（干跑为 None）。
    pub backup_path: Option<String>,
}

/// 应用一份修订方案；`dry_run=true` 时在事务内走完再回滚。
pub fn apply_revision(
    db: &StateDb,
    domain_id: &str,
    revision: &CourseRevisionSubmission,
    backup_dir: &Path,
    dry_run: bool,
) -> Result<(RevisionApplied, DryRunReport), String> {
    if db.domain_name(domain_id)?.is_none() {
        return Err(format!("状态库里没有领域行 {domain_id}"));
    }
    let limits = if db.has_user_nodes(domain_id)? {
        graph::GraphLimits::user_shaped()
    } else {
        graph::GraphLimits::default()
    };
    let before = graph::validate_with(&structural_spec(db, domain_id)?, limits);
    let backup_path = if dry_run {
        None
    } else {
        Some(write_backup(db, domain_id, backup_dir)?)
    };

    let tx = transaction(db)?;
    let mut new_ids: HashMap<String, String> = HashMap::new();
    let mut added = 0usize;
    let mut moved = 0usize;
    let mut renamed = 0usize;
    let mut retired = 0usize;
    let mut edges = 0usize;
    let mut specs_written = 0usize;

    // 1. 加节点（父先子后；父可以是同一份清单里的新节点）。
    for node in &revision.add_nodes {
        add_node(db, &tx, domain_id, node, &mut new_ids)?;
        added += 1;
    }

    // 2. 移动 / 改挂载 / 重排。
    for node in &revision.move_nodes {
        let node_id = resolve(&tx, domain_id, &new_ids, &node.node)?;
        let parent_id = resolve(&tx, domain_id, &new_ids, &node.parent)?;
        reparent_node_on(&tx, &node_id, Some(&parent_id))?;
        let before = placement_before(
            db,
            &tx,
            domain_id,
            &parent_id,
            &node_id,
            &node.placement,
            node.reference.as_deref(),
        )?;
        move_sibling_before_on(&tx, &node_id, before.as_deref())?;
        moved += 1;
    }

    // 3. 改名。
    for node in &revision.rename_nodes {
        let node_id = resolve(&tx, domain_id, &new_ids, &node.node)?;
        rename_node_on(&tx, &node_id, &node.label)?;
        renamed += 1;
    }

    // 4. 加依赖边。
    for edge in &revision.add_edges {
        let pre = resolve(&tx, domain_id, &new_ids, &edge.pre)?;
        let suc = resolve(&tx, domain_id, &new_ids, &edge.suc)?;
        if insert_edge_on(
            &tx,
            domain_id,
            &pre,
            &suc,
            &edge.kind,
            Some(edge.reason.as_str()),
            "revise",
        )? {
            edges += 1;
        }
    }

    // 5. 撤下（叶子先撤；有子节点的撤下会报错，让用户先挪走孩子）。
    for node in &revision.retire_nodes {
        let node_id = resolve(&tx, domain_id, &new_ids, &node.node)?;
        retire_node_on(&tx, &node_id, &node.reason)?;
        retired += 1;
    }

    // 6. 写规格（role / order / prereqs 由应用后的图重算）。
    for spec in &revision.specs {
        let node_id = resolve(&tx, domain_id, &new_ids, &spec.node)?;
        let chapter = chapter_spec(db, domain_id, &node_id, spec)?;
        let input = validate_spec_against_db(db, domain_id, &chapter)
            .map_err(|error| format!("规格《{}》被拒：{error}", spec.node))?;
        upsert_chapter_spec_on(&tx, domain_id, &input)?;
        specs_written += 1;
    }

    // 7. 起点只解析、不写 path_state——位置由「重开课程」统一改，避免悄悄挪用户。
    let start_node_id = match revision.start_node.as_deref() {
        Some(key) => Some(resolve(&tx, domain_id, &new_ids, key)?),
        None => None,
    };

    // 8. 应用后整图校验：只拒新增违规。
    let after_spec = structural_spec(db, domain_id)?;
    let after = graph::validate_with(&after_spec, limits);
    let violations: Vec<String> = after
        .iter()
        .filter(|item| !before.contains(item))
        .cloned()
        .collect();
    let after_nodes = db.list_nodes(domain_id)?;
    let branch_count = after_nodes.iter().filter(|node| node.depth == 2).count();
    let specs = db.list_chapter_specs(domain_id)?;
    let covered: HashSet<String> = specs.iter().map(|spec| spec.node_id.clone()).collect();
    let missing_specs = after_nodes
        .iter()
        .filter(|node| !covered.contains(&node.id))
        .count();
    let mut warnings = before.clone();
    if missing_specs > 0 {
        warnings.push(format!(
            "还有 {missing_specs} 个节点没有分章规格（本次只为改动到的节点写了规格）"
        ));
    }
    if let (Some(start), Some(current)) = (
        start_node_id.as_deref(),
        db.snapshot(domain_id)?.current_node_id.as_deref(),
    ) {
        let position = |id: &str| after_nodes.iter().position(|node| node.id == id);
        if let (Some(start), Some(current)) = (position(start), position(current)) {
            if start < current {
                warnings.push(
                    "新起点在当前位置之前；不勾选「重开课程」的话，「下一节」不会回头讲它"
                        .to_string(),
                );
            }
        }
    }

    let report = DryRunReport {
        ok: violations.is_empty(),
        violations,
        warnings: warnings.clone(),
        missing_specs,
        node_count: after_nodes.len(),
        branch_count,
    };
    let applied = RevisionApplied {
        added,
        moved,
        renamed,
        retired,
        edges,
        specs: specs_written,
        start_node_id,
        warnings,
        missing_specs,
        backup_path: backup_path.map(|path| path.display().to_string()),
    };

    if !report.ok {
        tx.rollback()
            .map_err(|e| format!("回滚修订事务失败: {e}"))?;
        if dry_run {
            return Ok((applied, report));
        }
        return Err(format!(
            "修订方案未通过整图校验：\n{}",
            report.violations.join("\n")
        ));
    }
    if dry_run {
        tx.rollback()
            .map_err(|e| format!("回滚修订事务失败: {e}"))?;
    } else {
        tx.commit().map_err(|e| format!("提交修订事务失败: {e}"))?;
    }
    Ok((applied, report))
}

fn add_node(
    db: &StateDb,
    tx: &Connection,
    domain_id: &str,
    node: &NewNode,
    new_ids: &mut HashMap<String, String>,
) -> Result<(), String> {
    let parent_id = match new_ids.get(&node.parent) {
        Some(id) => id.clone(),
        None => resolve_node_on(tx, domain_id, &node.parent)?,
    };
    let depth = node_depth_on(tx, &parent_id)? + 1;
    let row_id = insert_node_on(
        tx,
        domain_id,
        &node.label,
        node.summary.as_deref(),
        Some(&parent_id),
        depth,
        &node.evidence,
        "revise",
    )?;
    let sources = db.list_sources(domain_id)?;
    let by_id: HashMap<&str, &SourceRow> = sources
        .iter()
        .map(|source| (source.id.as_str(), source))
        .collect();
    // 补齐时 agent 可能刚用 fetch_source 抓过新页：允许 sources 里写 URL，
    // 编排层已把台账落库，这里按规范化 URL 找到来源行。
    let by_url: HashMap<String, &SourceRow> = sources
        .iter()
        .filter_map(|source| {
            source
                .url
                .as_deref()
                .map(|url| (normalize_url(url), source))
        })
        .collect();
    let mut verified = false;
    for reference in &node.sources {
        let (source_id, locator) = match reference {
            SourceRefSubmission::Id(id) => (id.as_str(), None),
            SourceRefSubmission::Full { id, locator } => (id.as_str(), locator.as_deref()),
        };
        let source = by_id
            .get(source_id)
            .copied()
            .or_else(|| by_url.get(&normalize_url(source_id)).copied());
        let Some(source) = source else {
            return Err(format!(
                "新节点《{}》引用了不存在的来源「{source_id}」（用已有来源 id，\
                 或先用 fetch_source 抓过这个 URL）",
                node.label
            ));
        };
        if source.fetched_at.is_some() || source.imported_by == "user" {
            verified = true;
        }
        tx.execute(
            "INSERT OR IGNORE INTO node_source (node_id, source_id, locator)
             VALUES (?1, ?2, ?3)",
            params![row_id, source.id, locator],
        )
        .map_err(|e| format!("写节点来源失败（{}）: {e}", node.label))?;
    }
    if node.evidence == "锚定依据" && !verified {
        return Err(format!(
            "新节点《{}》标了「锚定依据」，但没有引用已抓取 / 用户提供的来源",
            node.label
        ));
    }
    new_ids.insert(node.label.clone(), row_id);
    Ok(())
}
