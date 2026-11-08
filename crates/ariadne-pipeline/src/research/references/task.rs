//! 参考资料在阶段任务消息里的呈现。
//!
//! 清单放任务消息层（不写进 system 段）：模型每阶段都能看见「有哪些材料、
//! 正文在哪、能不能读」。构建阶段额外给出指纹，供 `sources[]` 逐字引用。

use super::index;
use super::types::ReferenceEntry;

/// 任务消息里最多列多少份（其余只报数，agent 可以自己读索引）。
const MAX_LISTED: usize = 12;

/// 取材阶段的清单：先读索引与材料，再联网补缺口。
pub(crate) fn study_block(refs: &[ReferenceEntry]) -> String {
    if refs.is_empty() {
        return String::new();
    }
    format!(
        "用户提供了 {} 份参考资料。**先读 {index}**（每份的类型 / 字数 / 是否可读 / 开头预览 / 小标题），\
         再按需用 read_file 读正文；不要把全部长文一次读进上下文。\
         不可读的媒体（如图片无 OCR、视频无字幕）只能当提示，**不能**声称看过。\
         材料能回答的部分不要重复联网检索，材料没有覆盖或需要最新事实时再联网。\n{}",
        refs.len(),
        index::compact(refs, MAX_LISTED),
        index = index::index_path()
    )
}

/// 构建阶段的清单：可读资料是**可核验来源**，`sources[]` 照抄 title 与 fingerprint、不写 url。
pub(crate) fn citation_block(refs: &[ReferenceEntry]) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let readable: Vec<&ReferenceEntry> = refs.iter().filter(|entry| entry.readable).collect();
    let mut out = format!(
        "用户提供了 {} 份参考资料（其中 {} 份可读）。可读资料是**已核验的本地材料**：\
         引用它们时，`sources[]` 条目写 `title` 与 `fingerprint`（逐字照抄下面的值）、**不要写 url**；\
         挂在这些来源上的节点可以标【锚定依据】，来源等级可标【锚定】。\
         材料里没有的内容仍按联网 / 推断口径标级。\n",
        refs.len(),
        readable.len()
    );
    if readable.is_empty() {
        out.push_str("（没有可读资料——不可读的媒体不能当来源。）\n");
    } else {
        out.push_str("可引用的可读资料：\n");
        for entry in readable.iter().take(MAX_LISTED) {
            out.push_str(&format!(
                "- 《{}》 fingerprint={} 正文：{}（{} 字{}）\n",
                entry.title,
                entry.content_hash,
                entry.file,
                entry.chars,
                if entry.truncated { "，已截断" } else { "" }
            ));
        }
    }
    let unreadable: Vec<&ReferenceEntry> = refs.iter().filter(|entry| !entry.readable).collect();
    if !unreadable.is_empty() {
        out.push_str("不可读、不能引用为来源的资料：\n");
        for entry in unreadable.iter().take(MAX_LISTED) {
            out.push_str(&format!(
                "- 《{}》（{}）：{}\n",
                entry.title,
                entry.kind,
                entry.note.as_deref().unwrap_or("读不到正文")
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, hash: &str, readable: bool) -> ReferenceEntry {
        ReferenceEntry {
            title: title.to_string(),
            source: format!("/tmp/{title}"),
            file: format!("references/01-{title}.md"),
            content_hash: hash.to_string(),
            chars: 1234,
            kind: "text".to_string(),
            truncated: false,
            snippet: String::new(),
            preview: "开头".to_string(),
            readable,
            note: (!readable).then(|| "读不到".to_string()),
            primary: false,
        }
    }

    #[test]
    fn study_block_points_at_index_and_paths() {
        let text = study_block(&[entry("讲义", "abc123", true)]);
        assert!(text.contains("references/index.md"));
        assert!(text.contains("《讲义》"));
        assert!(text.contains("references/01-讲义.md"));
    }

    #[test]
    fn citation_block_only_quotes_readable_fingerprints() {
        let text = citation_block(&[
            entry("讲义", "abc123", true),
            entry("截图", "def456", false),
        ]);
        assert!(text.contains("fingerprint=abc123"));
        assert!(!text.contains("fingerprint=def456"));
        assert!(text.contains("不可读、不能引用"));
    }

    #[test]
    fn empty_refs_produce_empty_blocks() {
        assert!(study_block(&[]).is_empty());
        assert!(citation_block(&[]).is_empty());
    }
}
