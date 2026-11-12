//! 抓取台账的**契约与纯逻辑**：URL 归一化、内容指纹、正文片段、标题抽取。
//!
//! 「来源必须可复核」在这条线上靠**台账**落地：只有工具真抓过的页才有
//! `content_hash` / `snippet`（落库时再盖 `fetched_at`）；模型凭记忆写下的 URL
//! 在库里这三列是空的——**空不等于拒绝**（校验器分层原则：只拒「写了但写错」，
//! 不拒「没写」），但它一眼可辨，事后能分清「真抓过」与「凭记忆写的」。

use url::Url;

/// 正文片段长度（字符）。
pub const SNIPPET_CHARS: usize = 200;

/// 一条抓取台账（工具层写，编排层读）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRecord {
    /// 请求的 URL（重定向前）。
    pub requested: String,
    /// 最终 URL（跟随重定向后）。
    pub url: String,
    /// 页面标题（从 HTML `<title>` 抽；非 HTML 或没有则空）。
    pub title: String,
    /// 正文内容指纹（同一份正文同一指纹）。
    pub content_hash: String,
    /// 正文开头片段（人工眼验用）。
    pub snippet: String,
    /// 正文字符数。
    pub chars: usize,
    /// 响应体是否被截断。
    pub truncated: bool,
}

impl FetchRecord {
    /// 查表键（请求 URL 与最终 URL 任一命中都算抓过）。
    pub fn keys(&self) -> [String; 2] {
        [normalize_url(&self.requested), normalize_url(&self.url)]
    }
}

/// URL 归一化（台账查表键）：去 fragment；路径尾斜杠去掉（根路径除外，根也去掉）；
/// scheme / host 小写（`url` crate 已保证），query 原样保留。
///
/// 解析不了就退回 `trim` 后的原文——归一化不是门槛，只是「同一个 URL 的常见写法
/// 要能对上」；对不上只会退化成「没查到台账」，不会造成误判。
pub fn normalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return trimmed.to_string();
    };
    let mut path = parsed.path().to_string();
    while path.ends_with('/') && path.len() > 1 {
        path.pop();
    }
    parsed.set_path(&path);
    parsed.set_fragment(None);
    let mut out = parsed.to_string();
    if parsed.path() == "/" && out.ends_with('/') {
        out.pop();
    }
    out
}

/// 正文内容指纹：FNV-1a 64 位（十六进制）。
///
/// 用途是**事后复核**「这条来源落库时抓到的到底是不是这页」，不是密码学哈希；
/// 只依赖 std，避免为它引入新依赖。
pub fn content_hash(text: &str) -> String {
    content_hash_bytes(text.as_bytes())
}

/// 字节内容指纹（与 [`content_hash`] 同算法；图片 / 视频等二进制资料用）。
pub fn content_hash_bytes(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// 网页正文落盘的文件名：完整内容指纹（16 位）+ `.md`。
///
/// **落盘与回读必须走同一条规则**：抓取工具用它命名，材料段用它拼「读取：」路径；
/// 两边各写一遍就会出现一边截断、一边不截断的打不开路径。
pub fn spill_file_name(hash: &str) -> String {
    format!("{hash}.md")
}

/// 折叠空白（多行正文压成一行，片段与标题都用它）。
pub fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 正文片段：折叠空白 + 截断到 [`SNIPPET_CHARS`]。
pub fn snippet(text: &str) -> String {
    let collapsed = collapse(text);
    if collapsed.chars().count() <= SNIPPET_CHARS {
        collapsed
    } else {
        let head: String = collapsed.chars().take(SNIPPET_CHARS).collect();
        format!("{head}…")
    }
}

/// ASCII 大小写不敏感的字节查找（不分配、不会切坏 UTF-8：ASCII 字节不可能落在多字节字符中间）。
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

/// 从 HTML 里抽 `<title>`（没有就空串）。
pub fn html_title(body: &str) -> String {
    let Some(start) = find_ascii_ci(body, "<title") else {
        return String::new();
    };
    let Some(gt) = body[start..].find('>') else {
        return String::new();
    };
    let content_start = start + gt + 1;
    let Some(end) = find_ascii_ci(&body[content_start..], "</title") else {
        return String::new();
    };
    collapse(&body[content_start..content_start + end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_same_page_same_key() {
        let a = normalize_url("HTTPS://Example.com/Docs/#intro");
        let b = normalize_url("https://example.com/Docs/");
        let c = normalize_url("https://example.com");
        assert_eq!(a, "https://example.com/Docs");
        assert_eq!(b, "https://example.com/Docs");
        assert_eq!(c, "https://example.com");
    }

    #[test]
    fn normalize_keeps_query_and_path() {
        assert_eq!(
            normalize_url("https://example.com/a/b?x=1#frag"),
            "https://example.com/a/b?x=1"
        );
    }

    #[test]
    fn hash_is_stable_and_content_sensitive() {
        assert_eq!(content_hash("同一份正文"), content_hash("同一份正文"));
        assert_ne!(content_hash("正文 A"), content_hash("正文 B"));
        assert_eq!(content_hash("").len(), 16);
    }

    /// 落盘文件名就是完整指纹 + `.md`（不再截断）。
    #[test]
    fn spill_name_is_the_full_hash() {
        assert_eq!(spill_file_name("67c75d080c183aa4"), "67c75d080c183aa4.md");
        assert_eq!(spill_file_name("deadbeef"), "deadbeef.md");
    }

    #[test]
    fn snippet_collapses_and_truncates() {
        assert_eq!(snippet("  多   行\n正文 "), "多 行 正文");
        let long = "字".repeat(SNIPPET_CHARS + 50);
        let cut = snippet(&long);
        assert_eq!(
            cut.chars().count(),
            SNIPPET_CHARS + 1,
            "截断到上限 + 省略号"
        );
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn html_title_is_extracted_case_insensitively() {
        assert_eq!(
            html_title("<HTML><TITLE> Python 官方教程 </TITLE>…"),
            "Python 官方教程"
        );
        assert_eq!(html_title("<html><body>没有标题</body></html>"), "");
        assert_eq!(html_title("不是 HTML"), "");
    }
}
