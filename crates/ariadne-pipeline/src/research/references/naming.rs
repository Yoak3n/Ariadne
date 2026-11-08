//! 参考资料的文件名 / URL 小工具（摄取与落地共用）。

use std::path::Path;

/// 标题 → 安全的正文文件名（不用中文标点 / 空格 / 路径分隔符）。
pub(super) fn sanitize_stem(title: &str) -> String {
    let mut out = String::new();
    for ch in title.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.chars().count() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "ref".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 文件名（没有就用兜底）。
pub(super) fn file_name(path: &Path, fallback: &str) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

/// 小写扩展名。
pub(super) fn extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|ext| ext.to_str())
}

/// URL 的最后一段文件名（去掉 query / fragment）。
pub(super) fn url_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("网页资料")
        .to_string()
}

/// URL 的扩展名（没有返回 None）。
pub(super) fn url_extension(url: &str) -> Option<&str> {
    let name = url.split(['?', '#']).next().unwrap_or(url);
    let name = name.rsplit('/').next().unwrap_or(name);
    name.rsplit_once('.').map(|(_, ext)| ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_keeps_cjk_and_drops_separators() {
        assert_eq!(
            sanitize_stem("第1章 Python 入门.pdf"),
            "第1章-Python-入门-pdf"
        );
        assert_eq!(sanitize_stem("线性代数 讲义.md"), "线性代数-讲义-md");
        assert_eq!(sanitize_stem("***"), "ref");
    }

    #[test]
    fn url_name_strips_query_and_fragment() {
        assert_eq!(url_name("https://example.com/a/b.pdf?x=1#p2"), "b.pdf");
        assert_eq!(url_name("https://example.com/"), "网页资料");
    }
}
