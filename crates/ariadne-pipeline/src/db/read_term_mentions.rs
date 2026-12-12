//! 术语提及读侧：把「术语在哪些结构文本里出现」算成派生投影。
//!
//! 只扫库里的结构文本（节点概述 / 分章规格 / 卡片一句话），不碰会话 JSONL；
//! 结果不落库，随资料抽屉载入时重算，避免维护一套会过期的提及状态机。
//!
//! 扫描算法在 [`crate::term_scan`]（纯函数、有单测）；本文件只负责取文本、
//! 跳过自身宿主、按宿主去重和生成短句。

use std::collections::{HashMap, HashSet};

use super::read_spec::parse_array;
use super::types::{TermMentionRow, TermRow};
use super::StateDb;
use crate::term_scan::{scan, Entry};

/// 一条 snippet 最多带多少字符。
const SNIPPET_CHARS: usize = 120;

/// 参与扫描的一段宿主文本。
struct HostText {
    /// `node` / `spec` / `card`。
    host_kind: &'static str,
    /// 宿主行 id（node_id 或 card_id）。
    host_id: String,
    /// 可跳转的节点（卡片锚点可能为空）。
    node_id: Option<String>,
    /// 展示名（节点名 / 卡片 concept）。
    host_label: String,
    /// 字段名（概述 / 学习目标 / …）。
    field: &'static str,
    /// 实际被扫描的文本。
    text: String,
}

impl StateDb {
    /// 领域内全部术语提及（按术语名 → 宿主排序）。
    ///
    /// 读失败时调用方可以降级为空：提及是辅助信息，不该让资料抽屉整体打不开。
    pub fn term_mentions(&self, domain_id: &str) -> Result<Vec<TermMentionRow>, String> {
        let terms = self.list_terms(domain_id)?;
        if terms.is_empty() {
            return Ok(Vec::new());
        }

        let mut entries = Vec::new();
        for term in &terms {
            entries.push(Entry {
                term_id: term.id.clone(),
                text: term.term.clone(),
                canonical: true,
            });
            for alias in &term.aliases {
                entries.push(Entry {
                    term_id: term.id.clone(),
                    text: alias.clone(),
                    canonical: false,
                });
            }
        }

        let terms_by_id: HashMap<&str, &TermRow> =
            terms.iter().map(|term| (term.id.as_str(), term)).collect();
        let mut seen: HashSet<(String, &'static str, String, &'static str)> = HashSet::new();
        let mut out = Vec::new();

        for host in self.mention_hosts(domain_id)? {
            for hit in scan(&host.text, &entries) {
                let Some(term) = terms_by_id.get(hit.term_id.as_str()) else {
                    continue;
                };
                // 术语自己的主节点（或主节点的规格）不再算「被提到」：
                // 术语行本来就挂在那一节，重复列一次只会制造噪音。
                if host.host_kind != "card" && host.node_id.as_deref() == term.node_id.as_deref() {
                    continue;
                }
                // 卡片讲的就是这个词条本身：一句话必然包含它，不算提及别处。
                if host.host_kind == "card" && host.host_label == term.term {
                    continue;
                }
                let key = (
                    term.id.clone(),
                    host.host_kind,
                    host.host_id.clone(),
                    host.field,
                );
                if !seen.insert(key) {
                    continue;
                }
                out.push(TermMentionRow {
                    term_id: term.id.clone(),
                    term: term.term.clone(),
                    host_kind: host.host_kind.to_string(),
                    host_id: host.host_id.clone(),
                    node_id: host.node_id.clone(),
                    host_label: host.host_label.clone(),
                    field: host.field.to_string(),
                    snippet: snippet(&host.text),
                });
            }
        }

        out.sort_by(|a, b| {
            a.term
                .cmp(&b.term)
                .then_with(|| a.host_kind.cmp(&b.host_kind))
                .then_with(|| a.host_label.cmp(&b.host_label))
                .then_with(|| a.field.cmp(&b.field))
        });
        Ok(out)
    }

    /// 取三类宿主文本：节点概述、分章规格字段、卡片一句话。
    fn mention_hosts(&self, domain_id: &str) -> Result<Vec<HostText>, String> {
        let mut hosts = Vec::new();

        let nodes = self.query_rows(
            "SELECT id, label, summary FROM node
             WHERE domain_id = ?1 AND retired_at IS NULL
               AND summary IS NOT NULL AND TRIM(summary) <> ''
             ORDER BY depth, label",
            domain_id,
            "节点概述",
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )?;
        for (node_id, label, summary) in nodes {
            hosts.push(HostText {
                host_kind: "node",
                host_id: node_id.clone(),
                node_id: Some(node_id),
                host_label: label,
                field: "概述",
                text: summary,
            });
        }

        let specs = self.query_rows(
            "SELECT s.node_id, n.label, s.objectives_json, s.scope_in_json,
                    s.scope_out_json, s.acceptance_json
             FROM chapter_spec s
             JOIN node n ON n.id = s.node_id
             WHERE s.domain_id = ?1 AND n.retired_at IS NULL
             ORDER BY s.order_index, s.id",
            domain_id,
            "分章规格文本",
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )?;
        for (node_id, label, objectives, scope_in, scope_out, acceptance) in specs {
            let fields = [
                ("学习目标", objectives),
                ("讲什么", scope_in),
                ("不讲什么", scope_out),
                ("验收点", acceptance),
            ];
            for (field, json) in fields {
                for text in parse_array(&json) {
                    if text.trim().is_empty() {
                        continue;
                    }
                    hosts.push(HostText {
                        host_kind: "spec",
                        host_id: node_id.clone(),
                        node_id: Some(node_id.clone()),
                        host_label: label.clone(),
                        field,
                        text,
                    });
                }
            }
        }

        let cards = self.query_rows(
            "SELECT id, concept, one_line, anchor_node_id FROM card
             WHERE domain_id = ?1 AND retired_at IS NULL AND TRIM(one_line) <> ''
             ORDER BY created_at, id",
            domain_id,
            "卡片一句话",
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )?;
        for (card_id, concept, one_line, anchor) in cards {
            hosts.push(HostText {
                host_kind: "card",
                host_id: card_id,
                node_id: anchor,
                host_label: concept,
                field: "一句话",
                text: one_line,
            });
        }

        Ok(hosts)
    }
}

/// 压平空白并截断，供抽屉里一行展示。
fn snippet(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = text.chars().take(SNIPPET_CHARS).collect();
    if text.chars().count() > SNIPPET_CHARS {
        out.push('…');
    }
    out
}
