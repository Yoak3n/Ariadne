//! 图谱提交（能力层 `submit_graph` 的批形状） → 领域层图谱契约。
//!
//! 两侧同形但独立定义（能力层不能反向依赖 pipeline）；转换只做字段搬运，
//! 结构校验仍由 [`super::validate`] 负责。

use ariadne_agent::domain::{
    EdgeSubmission, GraphSubmission, NodeSubmission, PathEntrySubmission, SourceRefSubmission,
    SourceSubmission, TermSubmission,
};

use super::types::{EdgeSpec, GraphSpec, NodeSpec, PathEntrySpec, SourceRef, SourceSpec, TermSpec};

impl From<GraphSubmission> for GraphSpec {
    fn from(submission: GraphSubmission) -> Self {
        Self {
            nodes: submission.nodes.into_iter().map(NodeSpec::from).collect(),
            edges: submission.edges.into_iter().map(EdgeSpec::from).collect(),
            terms: submission.terms.into_iter().map(TermSpec::from).collect(),
            path: submission.path,
            sources: submission
                .sources
                .into_iter()
                .map(SourceSpec::from)
                .collect(),
            path_entries: submission
                .path_entries
                .into_iter()
                .map(PathEntrySpec::from)
                .collect(),
        }
    }
}

impl From<NodeSubmission> for NodeSpec {
    fn from(node: NodeSubmission) -> Self {
        Self {
            id: node.id,
            label: node.label,
            summary: node.summary,
            parent: node.parent,
            depth: node.depth,
            tier: node.tier,
            evidence: node.evidence,
            sources: node.sources.into_iter().map(SourceRef::from).collect(),
        }
    }
}

impl From<EdgeSubmission> for EdgeSpec {
    fn from(edge: EdgeSubmission) -> Self {
        Self {
            pre: edge.pre,
            suc: edge.suc,
            kind: edge.kind,
            note: edge.note,
        }
    }
}

impl From<TermSubmission> for TermSpec {
    fn from(term: TermSubmission) -> Self {
        Self {
            term: term.term,
            aliases: term.aliases,
            definition: term.definition,
            familiarity: term.familiarity,
            node: term.node,
            prereqs: term.prereqs,
            source: term.source,
        }
    }
}

impl From<SourceSubmission> for SourceSpec {
    fn from(source: SourceSubmission) -> Self {
        Self {
            id: source.id,
            title: source.title,
            url: source.url,
            grade: source.grade,
            fingerprint: source.fingerprint,
        }
    }
}

impl From<SourceRefSubmission> for SourceRef {
    fn from(reference: SourceRefSubmission) -> Self {
        match reference {
            SourceRefSubmission::Id(id) => SourceRef::Id(id),
            SourceRefSubmission::Full { id, locator } => SourceRef::Full { id, locator },
        }
    }
}

impl From<PathEntrySubmission> for PathEntrySpec {
    fn from(entry: PathEntrySubmission) -> Self {
        Self {
            kind: entry.kind,
            node: entry.node,
            note: entry.note,
        }
    }
}
