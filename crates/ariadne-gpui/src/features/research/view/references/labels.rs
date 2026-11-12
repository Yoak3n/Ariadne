//! 资料的纯展示逻辑：类型名 / 显示名 / 网址判定 / chip 截断。
//! 无 IO、无 Tauri/gpui 句柄，单测在这里。

use ariadne_pipeline::research::ReferenceInput;

/// 网址是否像 http(s) 地址（与桌面端 `looksLikeUrl` 同口径）。
pub(super) fn looks_like_url(value: &str) -> bool {
    let lowered = value.trim().to_ascii_lowercase();
    lowered.starts_with("http://") || lowered.starts_with("https://")
}

/// 条目显示类型（后端 kind 的小写词）。
pub(super) fn kind_label(kind: &str) -> &'static str {
    match kind {
        "url" => "网址",
        "text" => "文本",
        _ => "文件",
    }
}

/// 条目显示名：文件取文件名，网址取原串，文本取首个非空行。
pub(super) fn reference_label(reference: &ReferenceInput) -> String {
    match reference.kind.as_str() {
        "url" => reference.value.clone(),
        "text" => reference
            .value
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| line.trim_start_matches('#').trim().to_string())
            .filter(|line| !line.is_empty())
            .unwrap_or_else(|| "粘贴的文本".to_string()),
        _ => reference
            .value
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&reference.value)
            .to_string(),
    }
}

/// chip 里不放大段网址 / 长首行：取前 48 字，超出补省略号。
pub(super) fn clip_label(label: &str) -> String {
    const MAX_CHARS: usize = 48;
    let mut chars = label.chars();
    let clipped: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{clipped}…")
    } else {
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(kind: &str, value: &str) -> ReferenceInput {
        ReferenceInput {
            kind: kind.to_string(),
            value: value.to_string(),
            title: None,
            primary: false,
        }
    }

    #[test]
    fn url_requires_http_scheme() {
        assert!(looks_like_url("https://example.com/a"));
        assert!(looks_like_url("HTTP://example.com"));
        assert!(!looks_like_url("example.com"));
        assert!(!looks_like_url("ftp://example.com"));
    }

    #[test]
    fn label_by_kind() {
        assert_eq!(
            reference_label(&reference("file", "/tmp/教材.pdf")),
            "教材.pdf"
        );
        assert_eq!(
            reference_label(&reference("file", r"C:\docs\笔记.md")),
            "笔记.md"
        );
        assert_eq!(
            reference_label(&reference("url", "https://example.com/x")),
            "https://example.com/x"
        );
        assert_eq!(
            reference_label(&reference("text", "\n## 我的笔记\n正文")),
            "我的笔记"
        );
        assert_eq!(reference_label(&reference("text", "\n\n")), "粘贴的文本");
    }

    #[test]
    fn long_labels_are_clipped() {
        let short = "短标题";
        assert_eq!(clip_label(short), short);

        let long = "あ".repeat(60);
        let clipped = clip_label(&long);
        assert_eq!(clipped.chars().count(), 49);
        assert!(clipped.ends_with('…'));
    }
}
