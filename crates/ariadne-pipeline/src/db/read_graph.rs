//! 读侧**图谱与路径**：节点、来源、术语、路径过程记录、路径当前位置。

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension};

use super::types::{EdgeRow, MaterialRow, NodeRow, PathEntryRow, SourceRow, TermPrereq, TermRow};
use super::StateDb;

impl StateDb {
    /// 路径当前位置（节点行 id；无则 None）。
    pub fn current_node_id(&self, domain_id: &str) -> Result<Option<String>, String> {
        super::state::conn(self)
            .query_row(
                "SELECT current_node_id FROM path_state WHERE domain_id = ?1",
                params![domain_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("读路径状态失败: {e}"))
            .map(|v| v.flatten())
    }

    /// 一个节点挂的来源 `(标题, 等级)`（旧读法：教学引用要带依据等级）。
    ///
    /// 教学 / 检查要读材料时用 [`Self::materials_of_node`]——它把 `locator` 与
    /// 正文路径一起带出来。
    pub fn sources_of_node(&self, node_id: &str) -> Result<Vec<(String, String)>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT s.title, s.grade FROM node_source ns
                 JOIN source s ON s.id = ns.source_id
                 WHERE ns.node_id = ?1
                 ORDER BY s.created_at, s.id",
            )
            .map_err(|e| format!("准备节点来源查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![node_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| format!("节点来源查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("节点来源读取失败: {e}"))
    }

    /// 一个节点挂的材料锚点（标题 / 等级 / 源内定位 / 正文路径）。
    ///
    /// `locator` 在 build 阶段写进 `node_source`；`path` 是用户资料的正文路径
    /// （相对 research 工作区）。教学与检查线据此「按材料讲、对着材料判」。
    pub fn materials_of_node(&self, node_id: &str) -> Result<Vec<MaterialRow>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT s.id, s.title, s.grade, s.url, s.path, ns.locator,
                        s.content_hash, s.snippet
                 FROM node_source ns
                 JOIN source s ON s.id = ns.source_id
                 WHERE ns.node_id = ?1
                 ORDER BY s.created_at, s.id, ns.locator",
            )
            .map_err(|e| format!("准备节点材料查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![node_id], |r| {
                Ok(MaterialRow {
                    source_id: r.get(0)?,
                    title: r.get(1)?,
                    grade: r.get(2)?,
                    url: r.get(3)?,
                    path: r.get(4)?,
                    locator: r.get(5)?,
                    content_hash: r.get(6)?,
                    snippet: r.get(7)?,
                })
            })
            .map_err(|e| format!("节点材料查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("节点材料读取失败: {e}"))
    }

    /// 三态计引用的材料（P5 评测）：每个在库节点 `(node_id, 有链, 有已抓链)`。
    ///
    /// 无链 = 没引用任何来源；有链但都没抓过 = 有引用待核；有已抓链 = 可支持。
    pub fn node_citation_states(
        &self,
        domain_id: &str,
    ) -> Result<Vec<(String, bool, bool)>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT n.id,
                        EXISTS(SELECT 1 FROM node_source ns WHERE ns.node_id = n.id) AS has_any,
                        EXISTS(SELECT 1 FROM node_source ns JOIN source s ON s.id = ns.source_id
                               WHERE ns.node_id = n.id AND s.fetched_at IS NOT NULL) AS supported
                 FROM node n WHERE n.domain_id = ?1 AND n.retired_at IS NULL
                 ORDER BY n.created_at, n.id",
            )
            .map_err(|e| format!("准备引用状态查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)? != 0,
                    r.get::<_, i64>(2)? != 0,
                ))
            })
            .map_err(|e| format!("引用状态查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("引用状态读取失败: {e}"))
    }

    /// 领域内**已真抓过**的来源 URL（去重、归一化）——证据门槛用。
    ///
    /// 续跑/复跑时，前一次 run 抓过的来源仍然算「抓过」（`fetched_at` 在库）。
    pub fn fetched_source_urls(
        &self,
        domain_id: &str,
    ) -> Result<std::collections::HashSet<String>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT url FROM source
                 WHERE domain_id = ?1 AND fetched_at IS NOT NULL AND url IS NOT NULL",
            )
            .map_err(|e| format!("准备已抓来源查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| r.get::<_, String>(0))
            .map_err(|e| format!("已抓来源查询失败: {e}"))?;
        let mut urls = std::collections::HashSet::new();
        for row in rows {
            let url = row.map_err(|e| format!("已抓来源读取失败: {e}"))?;
            urls.insert(ariadne_agent::domain::normalize_url(&url));
        }
        Ok(urls)
    }

    /// 领域是否已有在库（未撤下）的节点——续跑时判断图谱阶段可跳过。
    pub fn has_live_nodes(&self, domain_id: &str) -> Result<bool, String> {
        let count: i64 = super::state::conn(self)
            .query_row(
                "SELECT COUNT(*) FROM node WHERE domain_id = ?1 AND retired_at IS NULL",
                params![domain_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("统计节点失败: {e}"))?;
        Ok(count > 0)
    }

    /// 领域里是否已有用户手搭 / 种子节点（决定修订是否套 5–8 分支校验）。
    pub fn has_user_nodes(&self, domain_id: &str) -> Result<bool, String> {
        let count: i64 = super::state::conn(self)
            .query_row(
                "SELECT COUNT(*) FROM node
                 WHERE domain_id = ?1 AND created_by = 'user' AND retired_at IS NULL",
                params![domain_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("统计用户节点失败: {e}"))?;
        Ok(count > 0)
    }

    /// 节点名 → 行 id（未撤下；续跑跳过图谱阶段时，卡片挂载的标签解析用）。
    pub fn label_ids(&self, domain_id: &str) -> Result<HashMap<String, String>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT label, id FROM node
                 WHERE domain_id = ?1 AND retired_at IS NULL
                 ORDER BY created_at, id",
            )
            .map_err(|e| format!("准备节点标签查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![domain_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| format!("节点标签查询失败: {e}"))?;
        let mut map = HashMap::new();
        for row in rows {
            let (label, id) = row.map_err(|e| format!("节点标签读取失败: {e}"))?;
            // 同名标签保留最先出现的一行——与写侧 `label_ids` 的「先到先得」一致
            // （校验器已拒同名 label，这里是老库/导入路径的兜底）
            map.entry(label).or_insert(id);
        }
        Ok(map)
    }

    /// 节点列表（**按呈现树阅读序**；不含已撤下）。
    ///
    /// 排序 = 手排顺序优先、否则生成顺序：
    /// `sort_index` 是全树阅读序的全局序号（第一次手排时实体化 0..n-1），NULL 表示
    /// 「没手排过」。所以 `sort_index IS NULL` 先排（0 < 1 → 排过的手排值优先）、
    /// 再按 `sort_index`，最后退化到 `created_at, id`（生成顺序）。
    ///
    /// 为什么生成顺序有意义、以及为什么不能用 `ORDER BY depth, label`：见下面
    /// `list_nodes` 的历史注释与 `db::tests::node_order_follows_writer_not_alphabet`。
    /// 生成阶段是照教学顺序吐节点的（环境与工具 → 语言核心 → …），而中文码点序会
    /// 把「语言核心」排到中间——用户直接问过「语言核心怎么在中间？」。**别改回去。**
    pub fn list_nodes(&self, domain_id: &str) -> Result<Vec<NodeRow>, String> {
        self.query_rows(
            "SELECT id, label, parent_id, depth, scope, lifecycle, evidence_grade
             FROM node WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY sort_index IS NULL, sort_index, created_at, id",
            domain_id,
            "节点",
            |r| {
                Ok(NodeRow {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    parent_id: r.get(2)?,
                    depth: r.get(3)?,
                    scope: r.get(4)?,
                    lifecycle: r.get(5)?,
                    evidence_grade: r.get(6)?,
                })
            },
        )
    }

    /// 课表里的**下一节**（按树前序，见 [`super::syllabus`]）。
    ///
    /// 章是分组、不单独开课；当前位置是一章（旧位置）时从它的第一节起。
    /// 当前位置缺失或已不在图上时，从第一节起步——「下一节」永远有落点。
    /// （不用 `chapter_spec.order_index`：那是规格生成时刻的阅读序快照，手排后会漂。）
    pub fn next_node_after(
        &self,
        domain_id: &str,
        current: Option<&str>,
    ) -> Result<Option<NodeRow>, String> {
        let nodes = self.list_nodes(domain_id)?;
        Ok(super::syllabus::next_lesson(&nodes, current).cloned())
    }

    /// 来源列表（回溯入口：带抓取指纹的三列只有真抓过的来源才有值）。
    pub fn list_sources(&self, domain_id: &str) -> Result<Vec<SourceRow>, String> {
        self.query_rows(
            "SELECT id, grade, title, url, path, fingerprint, imported_by,
                    fetched_at, content_hash, snippet
             FROM source WHERE domain_id = ?1 ORDER BY grade, title",
            domain_id,
            "来源",
            |r| {
                Ok(SourceRow {
                    id: r.get(0)?,
                    grade: r.get(1)?,
                    title: r.get(2)?,
                    url: r.get(3)?,
                    path: r.get(4)?,
                    fingerprint: r.get(5)?,
                    imported_by: r.get(6)?,
                    fetched_at: r.get(7)?,
                    content_hash: r.get(8)?,
                    snippet: r.get(9)?,
                })
            },
        )
    }

    /// 依赖边列表（画布要连线：按 kind 区分依赖与相关；note 是边的解释）。
    pub fn list_edges(&self, domain_id: &str) -> Result<Vec<EdgeRow>, String> {
        self.query_rows(
            "SELECT id, pre_id, suc_id, kind, note FROM edge
             WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY kind, pre_id, suc_id",
            domain_id,
            "依赖边",
            |r| {
                Ok(EdgeRow {
                    id: r.get(0)?,
                    pre_id: r.get(1)?,
                    suc_id: r.get(2)?,
                    kind: r.get(3)?,
                    note: r.get(4)?,
                })
            },
        )
    }

    /// 术语列表（一句话解释 / 常见叫法 / 认识等级 / 挂图位置 / 出处 / 前置依赖）。
    ///
    /// 别名与前置依赖各自单独查一次再挂上（避免逐条 N+1）；前置带自己的等级——
    /// 调用方要标出「未接触的前置」，那才是能据此收敛解释边界的信号。
    pub fn list_terms(&self, domain_id: &str) -> Result<Vec<TermRow>, String> {
        let mut terms = self.query_rows(
            "SELECT id, term, definition, familiarity, node_id, source_id
             FROM term WHERE domain_id = ?1 AND retired_at IS NULL
             ORDER BY familiarity, term",
            domain_id,
            "术语",
            |r| {
                Ok(TermRow {
                    id: r.get(0)?,
                    term: r.get(1)?,
                    aliases: Vec::new(),
                    definition: r.get(2)?,
                    familiarity: r.get(3)?,
                    node_id: r.get(4)?,
                    source_id: r.get(5)?,
                    prereqs: Vec::new(),
                })
            },
        )?;

        let aliases = self.query_rows(
            "SELECT term_id, alias FROM term_alias
             WHERE domain_id = ?1
             ORDER BY term_id, alias",
            domain_id,
            "术语别名",
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        let mut aliases_by_term: HashMap<String, Vec<String>> = HashMap::new();
        for (term_id, alias) in aliases {
            aliases_by_term.entry(term_id).or_default().push(alias);
        }
        for t in &mut terms {
            if let Some(list) = aliases_by_term.remove(&t.id) {
                t.aliases = list;
            }
        }

        let pairs = self.query_rows(
            "SELECT owner.term, pre.term, pre.familiarity
             FROM term_prereq tp
             JOIN term owner ON owner.id = tp.term_id
             JOIN term pre   ON pre.id   = tp.prereq_term_id
             WHERE owner.domain_id = ?1 AND owner.retired_at IS NULL AND pre.retired_at IS NULL
             ORDER BY owner.term, pre.term",
            domain_id,
            "术语前置依赖",
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    TermPrereq {
                        term: r.get(1)?,
                        familiarity: r.get(2)?,
                    },
                ))
            },
        )?;

        let mut by_owner: HashMap<String, Vec<TermPrereq>> = HashMap::new();
        for (owner, prereq) in pairs {
            by_owner.entry(owner).or_default().push(prereq);
        }
        for t in &mut terms {
            if let Some(list) = by_owner.remove(&t.term) {
                t.prereqs = list;
            }
        }
        Ok(terms)
    }

    /// 路径过程记录（岔路 / 待补；未解决的排前面）。
    pub fn list_path_entries(&self, domain_id: &str) -> Result<Vec<PathEntryRow>, String> {
        self.query_rows(
            "SELECT id, kind, node_id, note, resolved_at, created_at
             FROM path_entry WHERE domain_id = ?1
             ORDER BY (resolved_at IS NOT NULL), created_at DESC",
            domain_id,
            "路径记录",
            |r| {
                Ok(PathEntryRow {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    node_id: r.get(2)?,
                    note: r.get(3)?,
                    resolved_at: r.get(4)?,
                    created_at: r.get(5)?,
                })
            },
        )
    }
}
