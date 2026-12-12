//! 术语提及扫描（纯函数）：在一段文本里找术语 / 别名出现的位置。
//!
//! 规则（不靠模型自觉，位置由代码算）：
//! - **最长优先**：先放长词，短词不抢占已占用区间；
//! - **同文本去重**：canonical 名优先于别名，避免同一处被两个词条重复认领；
//! - **ASCII 词边界**：`C` 不命中 `CPU`，`Go` 不命中 `Google`；
//! - **非 ASCII 单字跳过**：`的` / `是` 这类单字术语做正文匹配只会制造噪音，
//!   双字及以上才参与；ASCII 单字（如 `C` / `R`）仍可匹配，但有词边界兜底。
//!
//! 输出字节区间（UTF-8），调用方用 `snippet` 之类的方式按字符边界截取。

use std::collections::HashSet;

/// 一个待匹配词条：canonical 名或它的别名。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// 术语行 id。
    pub term_id: String,
    /// 待匹配文本（canonical 名或别名）。
    pub text: String,
    /// 是否 canonical 名（同文本冲突时优先）。
    pub canonical: bool,
}

/// 一次命中：术语行 id + 文本字节区间。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// 术语行 id。
    pub term_id: String,
    /// 起始字节偏移。
    pub start: usize,
    /// 结束字节偏移（不含）。
    pub end: usize,
}

/// 扫一段文本；返回按位置排序、区间互不重叠的命中。
pub fn scan(text: &str, entries: &[Entry]) -> Vec<Hit> {
    if text.is_empty() || entries.is_empty() {
        return Vec::new();
    }

    let mut sorted: Vec<&Entry> = entries
        .iter()
        .filter(|entry| !entry.text.trim().is_empty())
        .collect();
    // 长词优先；同长 canonical 优先；再按文本 / 词条 id 稳定收口。
    sorted.sort_by(|a, b| {
        b.text
            .chars()
            .count()
            .cmp(&a.text.chars().count())
            .then_with(|| b.canonical.cmp(&a.canonical))
            .then_with(|| a.text.cmp(&b.text))
            .then_with(|| a.term_id.cmp(&b.term_id))
    });

    let mut seen_text: HashSet<&str> = HashSet::new();
    let mut occupied: Vec<(usize, usize)> = Vec::new();
    let mut hits = Vec::new();

    for entry in sorted {
        if !seen_text.insert(entry.text.as_str()) {
            continue;
        }
        // 非 ASCII 单字不参与：中文单字在正文里几乎没有边界可依。
        if !entry.text.is_ascii() && entry.text.chars().count() < 2 {
            continue;
        }
        for (start, matched) in text.match_indices(entry.text.as_str()) {
            let end = start + matched.len();
            if occupied
                .iter()
                .any(|(used_start, used_end)| start < *used_end && *used_start < end)
            {
                continue;
            }
            if !boundary_ok(text, start, end, entry.text.as_str()) {
                continue;
            }
            occupied.push((start, end));
            hits.push(Hit {
                term_id: entry.term_id.clone(),
                start,
                end,
            });
        }
    }

    hits.sort_by_key(|hit| (hit.start, hit.end));
    hits
}

/// ASCII 词边界：只约束以 ASCII 字符开头 / 结尾的词条。
fn boundary_ok(text: &str, start: usize, end: usize, needle: &str) -> bool {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let starts_ascii = needle.chars().next().is_some_and(|c| c.is_ascii());
    let ends_ascii = needle.chars().next_back().is_some_and(|c| c.is_ascii());
    if starts_ascii && text[..start].chars().next_back().is_some_and(is_word) {
        return false;
    }
    if ends_ascii && text[end..].chars().next().is_some_and(is_word) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(term_id: &str, text: &str, canonical: bool) -> Entry {
        Entry {
            term_id: term_id.to_string(),
            text: text.to_string(),
            canonical,
        }
    }

    /// 长词优先：短词不抢占长词区间。
    #[test]
    fn longest_match_wins() {
        let entries = vec![entry("t1", "循环", true), entry("t2", "事件循环", true)];
        let hits = scan("事件循环是运行器的核心", &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term_id, "t2");
    }

    /// 别名参与匹配，且命中归到 canonical 词条 id。
    #[test]
    fn alias_matches_its_term() {
        let entries = vec![entry("t1", "协程", true), entry("t1", "coroutine", false)];
        let hits = scan("coroutine 可以挂起", &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term_id, "t1");
    }

    /// 同一文本既是 canonical 又是别人的别名：canonical 优先。
    #[test]
    fn canonical_beats_alias_for_same_text() {
        let entries = vec![
            entry("alias_owner", "并发", false),
            entry("canonical", "并发", true),
        ];
        let hits = scan("并发是同时处理多件事", &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term_id, "canonical");
    }

    /// 区间不重叠：长词占住后，短词不再重复命中。
    #[test]
    fn hits_do_not_overlap() {
        let entries = vec![entry("ab", "AB", true), entry("b", "B", true)];
        let hits = scan("AB", &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term_id, "ab");
    }

    /// ASCII 词边界：`C` 不命中 `CPU`，但独立出现时命中。
    #[test]
    fn ascii_word_boundary() {
        let entries = vec![entry("c", "C", true)];
        assert!(scan("CPU 是中央处理器", &entries).is_empty());
        let hits = scan("学 C 语言", &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term_id, "c");
    }

    /// 非 ASCII 单字跳过，双字正常。
    #[test]
    fn skips_single_cjk_char() {
        let entries = vec![entry("de", "的", true), entry("hanshu", "函数", true)];
        let hits = scan("的函数式编程", &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].term_id, "hanshu");
    }

    /// 同一词条多次出现都保留（由查询层决定是否按宿主去重）。
    #[test]
    fn keeps_multiple_occurrences() {
        let entries = vec![entry("go", "Go", true)];
        let hits = scan("Go 很快；Go 还能并发", &entries);
        assert_eq!(hits.len(), 2);
    }
}
