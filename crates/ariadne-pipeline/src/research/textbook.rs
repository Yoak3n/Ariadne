//! 教材骨架：主教材标记、构建阶段的取材说明、材料覆盖提示。
//!
//! 只在用户显式标记了一份**可读**主教材时启用。它改变两件事：
//! 1. 构建阶段把主教材当**取材来源与 locator 依据**（节点名可沿用教材标题），
//!    但大纲按学习者起点与教学顺序排，不按教材章序；
//! 2. 构建后把 `node.sort_index` 实体化成前序（章 1 → 其节 → 章 2）。
//!
//! 没有主教材时本模块不产生任何指令，线① 保持原来的主题图行为。

use super::references::ReferenceEntry;
use crate::graph::GraphSpec;

/// 本次 run 的主教材（必须可读；不可读的主教材不算）。
pub(super) fn primary(references: &[ReferenceEntry]) -> Option<&ReferenceEntry> {
    references
        .iter()
        .find(|entry| entry.primary && entry.readable)
}

/// 构建阶段的任务消息块；没有主教材时返回空串。
pub(super) fn block(primary: Option<&ReferenceEntry>, workspace: &str) -> String {
    let Some(primary) = primary else {
        return String::new();
    };
    let body = format!("{}/{}", workspace.trim_end_matches('/'), primary.file);
    format!(
        "# 教材骨架（主教材是取材来源，不是大纲）\n\
         主教材：《{}》 指纹={} 正文={body}（绝对路径，在工作区内；先读 references/index.md 再读正文）\n\
         取材要求：先读主教材的目录 / 小标题；节点名可以沿用教材标题；\
         能对上教材章节的节点在 `sources[]` 里引用这份材料（指纹逐字照抄），并用 \
         `{{\"id\":\"S1\",\"locator\":\"第 3 章 / 3.2\"}}` 的写法把 locator 指到具体章 / 节。\
         大纲按学习者起点与教学顺序排，不按教材章序；不要因为教材第一章是「类型」就把类型放第一节。\n",
        primary.title, primary.content_hash
    )
}

/// 教材覆盖提示：列出没有引用主教材 locator 的节点。
///
/// 只做提示，不拒收：零基础课程会补教材没有的基础语法节点，强制每个节点都挂教材
/// 会把它们挡在门外。返回逐条缺口（空 = 全挂上了）；主教材不在 `sources[]` 里时
/// 返回一条总说明，提醒模型先把主教材作为来源条目写进去。
pub(super) fn check_coverage(spec: &GraphSpec, fingerprint: &str) -> Vec<String> {
    let fingerprint = fingerprint.trim().to_ascii_lowercase();
    let Some(primary_id) = spec
        .sources
        .iter()
        .find(|source| source.fingerprint.trim().to_ascii_lowercase() == fingerprint)
        .map(|source| source.id.as_str())
    else {
        return vec![format!(
            "sources[] 里没有主教材（指纹 {fingerprint}）：先把主教材作为来源条目写进 sources[]，\
             再在节点上引用它并写 locator"
        )];
    };

    let mut missing = Vec::new();
    for node in &spec.nodes {
        // 根是领域挂载点，不是教材的一节。
        if node.parent.is_none() {
            continue;
        }
        let anchored = node.sources.iter().any(|source| {
            source.id() == primary_id
                && source
                    .locator()
                    .map(|locator| !locator.trim().is_empty())
                    .unwrap_or(false)
        });
        if !anchored {
            missing.push(format!(
                "《{}》没有引用主教材（id={primary_id}）的有效 locator（章/节）",
                node.label
            ));
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(primary: bool, readable: bool) -> ReferenceEntry {
        ReferenceEntry {
            title: "xv6 book".into(),
            source: "/tmp/xv6-book.pdf".into(),
            file: "references/01-xv6-book.md".into(),
            content_hash: "abc123".into(),
            chars: 100,
            kind: "pdf".into(),
            truncated: false,
            snippet: "第 1 章".into(),
            preview: "第 1 章".into(),
            readable,
            note: None,
            primary,
        }
    }

    fn spec(nodes: &str, sources: &str) -> GraphSpec {
        serde_json::from_str(&format!("{{\"nodes\":[{nodes}],\"sources\":[{sources}]}}")).unwrap()
    }

    #[test]
    fn primary_must_be_marked_and_readable() {
        let refs = vec![entry(true, true), entry(false, true)];
        assert_eq!(primary(&refs).unwrap().title, "xv6 book");
        let unreadable = vec![entry(true, false)];
        assert!(primary(&unreadable).is_none(), "不可读的主教材不算");
    }

    #[test]
    fn block_names_the_primary_and_the_locator_shape() {
        let refs = vec![entry(true, true)];
        let text = block(primary(&refs), "/tmp/ws");
        assert!(text.contains("《xv6 book》"));
        assert!(text.contains("指纹=abc123"));
        assert!(text.contains("/tmp/ws/references/01-xv6-book.md"));
        assert!(text.contains("locator"));
    }

    #[test]
    fn no_primary_means_no_block() {
        assert!(block(None, "/tmp/ws").is_empty());
    }

    #[test]
    fn coverage_flags_nodes_without_the_primary_locator() {
        let spec = spec(
            r#"{"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
               {"id":"A","label":"进程","parent":"R","depth":2,"evidence":"锚定依据",
                "sources":[{"id":"S1","locator":"第 3 章"}]},
               {"id":"B","label":"文件系统","parent":"R","depth":2,"evidence":"仅联网源"}"#,
            r#"{"id":"S1","title":"xv6 book","grade":"锚定","fingerprint":"abc123"}"#,
        );
        let gaps = check_coverage(&spec, "abc123");
        assert_eq!(gaps.len(), 1);
        assert!(gaps[0].contains("文件系统"));
        assert!(!gaps[0].contains("进程"));
    }

    #[test]
    fn coverage_passes_when_every_non_root_node_is_anchored() {
        let spec = spec(
            r#"{"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
               {"id":"A","label":"进程","parent":"R","depth":2,"evidence":"锚定依据",
                "sources":[{"id":"S1","locator":"第 3 章"}]}"#,
            r#"{"id":"S1","title":"xv6 book","grade":"锚定","fingerprint":"ABC123"}"#,
        );
        assert!(check_coverage(&spec, "abc123").is_empty());
    }

    #[test]
    fn missing_primary_source_is_reported_once() {
        let spec = spec(
            r#"{"id":"R","label":"根","depth":1,"evidence":"属推断待验"}"#,
            r#"{"id":"S9","title":"别的来源","grade":"参考","fingerprint":"other"}"#,
        );
        let gaps = check_coverage(&spec, "abc123");
        assert_eq!(gaps.len(), 1);
        assert!(gaps[0].contains("sources[] 里没有主教材"));
    }
}
