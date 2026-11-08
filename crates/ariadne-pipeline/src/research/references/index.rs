//! 参考资料索引：agent 先读它，再按需读正文。
//!
//! 索引解决「自主且高效翻阅」：每份材料给出类型、字符数、是否可读、来源、
//! 正文路径、开头预览与小标题；长文不会被一次性塞进上下文。

use std::path::Path;

use super::types::{ReferenceEntry, INDEX_FILE};

/// 预览长度（索引 / 任务消息）。
const PREVIEW_CHARS: usize = 320;

/// 生成完整索引文件（写盘用）。
pub(super) fn render(workspace: &Path, entries: &[ReferenceEntry]) -> String {
    let mut out = String::new();
    out.push_str("# 参考资料索引\n\n");
    out.push_str(&format!(
        "共 {} 份。**先读本索引，再按需用 read_file 读正文；不要把全部长文一次读进上下文。**\
         不可读的媒体只作提示，不能当【锚定】依据。\n\n",
        entries.len()
    ));
    for (index, entry) in entries.iter().enumerate() {
        out.push_str(&format!(
            "## {}. 《{}》\n- 类型：{}；{}；{}\n- 来源：{}\n",
            index + 1,
            entry.title,
            entry.kind,
            if entry.chars > 0 {
                format!("{} 字", entry.chars)
            } else {
                "无正文".to_string()
            },
            if entry.readable {
                "可读"
            } else {
                "不可读"
            },
            entry.source
        ));
        if entry.readable {
            out.push_str(&format!("- 正文：{}\n", entry.file));
            if !entry.preview.is_empty() {
                out.push_str(&format!(
                    "- 开头：{}\n",
                    one_line(&entry.preview, PREVIEW_CHARS)
                ));
            }
            let headings = headings_of(workspace, entry);
            if !headings.is_empty() {
                out.push_str(&format!("- 小标题：{}\n", headings.join(" / ")));
            }
        } else if let Some(note) = &entry.note {
            out.push_str(&format!("- 说明：{}\n", one_line(note, PREVIEW_CHARS)));
        }
        if entry.truncated {
            out.push_str("- 注意：正文超长，已截断\n");
        }
        out.push('\n');
    }
    out
}

/// 任务消息里的紧凑清单：每份一行标题 + 一行预览（不可读给说明）。
pub(super) fn compact(entries: &[ReferenceEntry], limit: usize) -> String {
    let mut out = String::new();
    for entry in entries.iter().take(limit) {
        out.push_str(&format!(
            "- 《{}》（{}，{}，{} 字）正文：{}\n",
            entry.title,
            entry.kind,
            if entry.readable {
                "可读"
            } else {
                "不可读"
            },
            entry.chars,
            entry.file
        ));
        if entry.readable && !entry.preview.is_empty() {
            out.push_str(&format!("  开头：{}\n", one_line(&entry.preview, 160)));
        } else if let Some(note) = &entry.note {
            out.push_str(&format!("  说明：{}\n", one_line(note, 160)));
        }
    }
    if entries.len() > limit {
        out.push_str(&format!(
            "- …（另有 {} 份；完整清单见 {}）\n",
            entries.len() - limit,
            index_path()
        ));
    }
    out
}

/// 索引文件的相对路径（任务消息里直接给）。
pub(super) fn index_path() -> String {
    format!("references/{INDEX_FILE}")
}

/// 读正文前 128KB，抽 Markdown 小标题（最多 12 个）。
fn headings_of(workspace: &Path, entry: &ReferenceEntry) -> Vec<String> {
    if !entry.file.ends_with(".md") {
        return Vec::new();
    }
    let path = workspace.join(&entry.file);
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    let slice = &bytes[..bytes.len().min(128 * 1024)];
    let text = String::from_utf8_lossy(slice);
    let mut headings = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('#') else {
            continue;
        };
        let title = rest.trim_start_matches('#').trim();
        if title.is_empty() || title == entry.title {
            continue;
        }
        if !headings.iter().any(|existing| existing == title) {
            headings.push(title.to_string());
        }
        if headings.len() >= 12 {
            break;
        }
    }
    headings
}

/// 多行说明压成一行（任务消息不因换行散架）。
fn one_line(text: &str, max: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max {
        collapsed
    } else {
        let head: String = collapsed.chars().take(max).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, readable: bool) -> ReferenceEntry {
        ReferenceEntry {
            title: title.to_string(),
            source: format!("/tmp/{title}"),
            file: format!("references/01-{title}.md"),
            content_hash: "abc".into(),
            chars: 100,
            kind: "text".into(),
            truncated: false,
            snippet: "开头".into(),
            preview: "开头预览".into(),
            readable,
            note: (!readable).then(|| "读不到".to_string()),
            primary: false,
        }
    }

    #[test]
    fn render_marks_unreadable_media() {
        let text = render(
            Path::new("/tmp"),
            &[entry("图片", false), entry("讲义", true)],
        );
        assert!(text.contains("不可读"));
        assert!(text.contains("可读"));
        assert!(text.contains("说明：读不到"));
    }

    #[test]
    fn compact_limits_entries_and_points_to_index() {
        let entries: Vec<_> = (0..5).map(|i| entry(&format!("资料{i}"), true)).collect();
        let text = compact(&entries, 2);
        assert!(text.contains("资料0"));
        assert!(!text.contains("资料2"));
        assert!(text.contains("另有 3 份"));
        assert!(text.contains("references/index.md"));
    }
}
