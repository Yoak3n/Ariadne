//! 全景图主体落库：节点、来源、节点↔来源、依赖边。

use std::collections::{HashMap, HashSet};

use ariadne_agent::domain::{normalize_url, FetchRecord};
use rusqlite::{params, Connection};

use super::util::{new_id, normalize_note, now_iso};
use super::StateDb;
use crate::graph::{GraphSpec, NodeSpec, SourceSpec};

/// 在抓取台账里按 URL 找一条（请求 URL 或最终 URL 任一命中）。
fn find_fetched<'a>(fetched: &'a [FetchRecord], url: &str) -> Option<&'a FetchRecord> {
    let key = normalize_url(url);
    fetched.iter().find(|record| record.keys().contains(&key))
}

/// 节点落库结果。
#[derive(Default)]
pub(super) struct NodeInsert {
    /// spec 内 id → 行 id。
    pub(super) row_ids: HashMap<String, String>,
    /// label → 行 id（卡片挂载解析用）。
    pub(super) label_ids: HashMap<String, String>,
    /// 根节点行 id。
    pub(super) root_id: String,
}

/// 节点按「父先子后」排序，并带上重算深度（外键要求父先落）。
pub(super) fn order_nodes(spec: &GraphSpec) -> Vec<(&NodeSpec, i64)> {
    let parent_of: HashMap<&str, Option<&str>> = spec
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent.as_deref()))
        .collect();
    let depth_of = |id: &str| -> i64 {
        let mut depth = 1i64;
        let mut cur = parent_of.get(id).copied().flatten();
        while let Some(p) = cur {
            depth += 1;
            cur = parent_of.get(p).copied().flatten();
        }
        depth
    };
    let mut ordered: Vec<(&NodeSpec, i64)> =
        spec.nodes.iter().map(|n| (n, depth_of(&n.id))).collect();
    ordered.sort_by_key(|(_, d)| *d);
    ordered
}

impl StateDb {
    /// 节点落库（父先子后，`parent_id` 按已落行 id 解析）。
    pub(super) fn insert_nodes(
        conn: &Connection,
        domain_id: &str,
        ordered: &[(&NodeSpec, i64)],
        created_by: &str,
        now: &str,
    ) -> Result<NodeInsert, String> {
        let mut out = NodeInsert::default();
        for (node, depth) in ordered {
            let row_id = new_id("nod");
            let parent_row = node
                .parent
                .as_deref()
                .and_then(|p| out.row_ids.get(p).cloned());
            conn
                .execute(
                    "INSERT INTO node (id, domain_id, label, summary, parent_id, depth, scope,
                                       lifecycle, evidence_grade, created_by, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, '全景', '待补', ?7, ?8, ?9, ?9)",
                    params![
                        row_id,
                        domain_id,
                        node.label,
                        node.summary,
                        parent_row,
                        depth,
                        node.evidence,
                        created_by,
                        now
                    ],
                )
                .map_err(|e| format!("写 node 失败({}): {e}", node.label))?;
            if *depth == 1 {
                out.root_id = row_id.clone();
            }
            // 同名标签先到先得（与 `label_index` 读侧一致；校验器已拒同名，这里是老库兜底）
            out.label_ids
                .entry(node.label.clone())
                .or_insert(row_id.clone());
            out.row_ids.insert(node.id.clone(), row_id);
        }
        Ok(out)
    }

    /// 落来源表；返回 spec 内短 id → source 行 id，以及**带可核验指纹的来源条数**。
    ///
    /// `fetched` 是本轮抓取台账：带了 URL 的来源在这里对账——
    /// 命中的（`fetch_source` 真抓过）才盖上 `fetched_at` / `content_hash` / `snippet`；
    /// 没命中的三列为空（**不拒收**，只是「凭记忆写的」一眼可辨）。
    ///
    /// 无 URL 的来源按 `fingerprint` 对账用户参考资料：命中则**复用**已落库的
    /// `imported_by='user'` 行（同一份材料不重复出行），等级以本次图谱提交为准。
    pub(super) fn insert_sources(
        conn: &Connection,
        domain_id: &str,
        sources: &[SourceSpec],
        fetched: &[FetchRecord],
        now: &str,
    ) -> Result<(HashMap<String, String>, usize), String> {
        let mut map = HashMap::new();
        let mut with_fingerprint = 0usize;
        for s in sources {
            let url = s
                .url
                .as_deref()
                .map(str::trim)
                .filter(|url| !url.is_empty());
            let imported_by = if url.is_some() { "web" } else { "user" };
            let hit = url.and_then(|url| find_fetched(fetched, url));
            // 已落库的可核验来源：用户提供的网页在摄取时已抓过（按 URL 复用）；
            // 本地资料按内容指纹复用。避免同一份材料在 build 里重复出行。
            let stored_row = if hit.is_some() {
                None
            } else if let Some(url) = url {
                super::reference::find_fetched_source_by_url(conn, domain_id, url)?
            } else {
                super::reference::find_user_source(conn, domain_id, &s.fingerprint)?
            };
            if hit.is_some() || stored_row.is_some() {
                with_fingerprint += 1;
            }
            let row_id = if let Some(existing) = stored_row {
                conn.execute(
                    "UPDATE source SET grade = ?1 WHERE id = ?2",
                    params![s.grade, existing],
                )
                .map_err(|e| format!("更新用户资料来源失败({}): {e}", s.title))?;
                existing
            } else {
                let row_id = new_id("src");
                conn.execute(
                    "INSERT INTO source (id, domain_id, grade, title, url, fingerprint,
                                             imported_by, created_at, fetched_at, content_hash, snippet)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        row_id,
                        domain_id,
                        s.grade,
                        s.title,
                        url,
                        s.fingerprint,
                        imported_by,
                        now,
                        hit.map(|_| now),
                        hit.map(|record| record.content_hash.as_str()),
                        hit.map(|record| record.snippet.as_str()),
                    ],
                )
                .map_err(|e| format!("写 source 失败({}): {e}", s.title))?;
                row_id
            };
            map.insert(s.id.clone(), row_id);
        }
        Ok((map, with_fingerprint))
    }

    /// 抓取即持久化：把抓取台账**无条件**落进 source 表（run 收尾调用，与图谱
    /// 是否落库无关）。
    ///
    /// 此前台账只在 build 成功时经 `insert_sources` 落库——门槛拒收一次，本轮
    /// 真抓的页就全丢，「历史已抓」（[`StateDb::fetched_source_urls`]，证据门槛
    /// 与续跑的验收依据）永远建立不起来。grade 暂记【目录级】（正式评级由图谱
    /// 来源行决定）；同一 URL 已有可核验行则跳过。
    pub fn persist_fetched_sources(
        &self,
        domain_id: &str,
        fetched: &[FetchRecord],
        now: &str,
    ) -> Result<usize, String> {
        let mut written = 0usize;
        for record in fetched {
            for url in record.keys() {
                let exists: bool = self
                    .conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM source
                                       WHERE domain_id = ?1 AND url = ?2 AND fetched_at IS NOT NULL)",
                        params![domain_id, url],
                        |r| r.get(0),
                    )
                    .map_err(|e| format!("查重来源失败: {e}"))?;
                if exists {
                    continue;
                }
                let title = if record.title.is_empty() {
                    "（未命名来源）"
                } else {
                    &record.title
                };
                let written_row = self
                    .conn
                    .execute(
                        "INSERT INTO source (id, domain_id, grade, title, url, fingerprint,
                                                 imported_by, created_at, fetched_at, content_hash, snippet)
                             VALUES (?1, ?2, '目录级', ?3, ?4, ?5, 'web', ?6, ?7, ?8, ?9)",
                        params![
                            new_id("src"),
                            domain_id,
                            title,
                            url,
                            &record.content_hash,
                            now,
                            now,
                            &record.content_hash,
                            &record.snippet,
                        ],
                    )
                    .map_err(|e| format!("持久化抓取台账失败({url}): {e}"))?;
                written += written_row;
            }
        }
        Ok(written)
    }

    /// 续跑恢复：把工作区 `sources/` 里已抓过的页补回台账。
    ///
    /// `fetch_source` 的落盘文件第一行是 `# <最终 URL>`，文件名是内容指纹；
    /// 旧版只在 run 收尾落台账，中途停掉就「抓过但库里没有」。这条恢复路径
    /// 从磁盘重建 `(url, content_hash, snippet)`，让续跑的证据门槛仍认得它们。
    pub fn persist_recovered_sources(
        &self,
        domain_id: &str,
        sources: &[(String, String, String)],
        now: &str,
    ) -> Result<usize, String> {
        let mut written = 0usize;
        for (url, hash, snippet) in sources {
            let exists: bool = self
                .conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM source
                                   WHERE domain_id = ?1 AND url = ?2 AND fetched_at IS NOT NULL)",
                    params![domain_id, url],
                    |r| r.get(0),
                )
                .map_err(|e| format!("查重恢复来源失败: {e}"))?;
            if exists {
                continue;
            }
            let written_row = self
                .conn
                .execute(
                    "INSERT INTO source (id, domain_id, grade, title, url, fingerprint,
                                             imported_by, created_at, fetched_at, content_hash, snippet)
                         VALUES (?1, ?2, '目录级', ?3, ?3, ?4, 'web', ?5, ?5, ?4, ?6)",
                    params![new_id("src"), domain_id, url, hash, now, snippet],
                )
                .map_err(|e| format!("恢复抓取来源失败({url}): {e}"))?;
            written += written_row;
        }
        Ok(written)
    }

    /// 节点 ↔ 来源挂载（同一 (节点,来源,定位) 只落一次）。
    pub(super) fn link_node_sources(
        conn: &Connection,
        ordered: &[(&NodeSpec, i64)],
        row_ids: &HashMap<String, String>,
        source_rows: &HashMap<String, String>,
    ) -> Result<usize, String> {
        let mut linked: HashSet<(String, String, Option<String>)> = HashSet::new();
        let mut count = 0;
        for (node, _) in ordered {
            let Some(node_row) = row_ids.get(&node.id) else {
                continue;
            };
            for r in &node.sources {
                let Some(source_row) = source_rows.get(r.id()) else {
                    continue;
                };
                let key = (
                    node_row.clone(),
                    source_row.clone(),
                    r.locator().map(str::to_string),
                );
                if !linked.insert(key) {
                    continue;
                }
                conn.execute(
                    "INSERT OR IGNORE INTO node_source (node_id, source_id, locator)
                         VALUES (?1, ?2, ?3)",
                    params![node_row, source_row, r.locator()],
                )
                .map_err(|e| format!("写 node_source 失败({}): {e}", node.label))?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// 依赖边（端点解析不到的直接跳过，结构校验已在前置关卡拦过）。
    pub(super) fn insert_edges(
        conn: &Connection,
        domain_id: &str,
        spec: &GraphSpec,
        row_ids: &HashMap<String, String>,
        created_by: &str,
        now: &str,
    ) -> Result<usize, String> {
        let mut count = 0;
        for e in &spec.edges {
            let (Some(pre), Some(suc)) = (row_ids.get(&e.pre), row_ids.get(&e.suc)) else {
                continue;
            };
            let note = normalize_note(e.note.as_deref());
            let inserted = conn
                .execute(
                    "INSERT OR IGNORE INTO edge (id, domain_id, pre_id, suc_id, kind, note, created_by, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![new_id("edg"), domain_id, pre, suc, e.kind, note, created_by, now],
                )
                .map_err(|e| format!("写 edge 失败: {e}"))?;
            // 重复边（含已撤下占着唯一键）INSERT OR IGNORE 写 0 行，别把计数虚报。
            count += inserted;
        }
        Ok(count)
    }

    /// 教材模式：把全树阅读序实体化成前序（按节点 label 更新 `sort_index`）。
    ///
    /// 只在构建成功后调用；默认模式不调用，`sort_index` 保持 NULL（按生成顺序读）。
    pub fn apply_preorder(&self, domain_id: &str, labels: &[String]) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开教材前序事务失败: {e}"))?;
        let now = now_iso();
        for (index, label) in labels.iter().enumerate() {
            tx.execute(
                "UPDATE node SET sort_index = ?1, updated_at = ?2
                 WHERE domain_id = ?3 AND label = ?4 AND retired_at IS NULL",
                params![index as i64, now, domain_id, label],
            )
            .map_err(|e| format!("写教材前序失败({label}): {e}"))?;
        }
        tx.commit().map_err(|e| format!("提交教材前序失败: {e}"))
    }
}
