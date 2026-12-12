//! 引用块的输入解析与标签：文件 + 行区间、URL、选段的源码行号。
//!
//! 纯逻辑，不碰 gpui；规则都在单测里钉着。

use std::ops::Range;

use ariadne_pipeline::chat::reference::ReferenceBlock;

/// 解析「文件路径 + 可选行区间」。
///
/// 行区间写法：`10`、`10-20`、`10–20`、`L10-L20`；空 = 整个文件。
pub(crate) fn file_reference(
    path_input: &str,
    lines_input: &str,
) -> Result<ReferenceBlock, String> {
    let path = path_input.trim();
    if path.is_empty() {
        return Err("文件路径不能为空".to_string());
    }
    let (start, end) = parse_lines(lines_input)?;
    Ok(ReferenceBlock::File {
        label: file_label(path, start, end),
        path: path.to_string(),
        start,
        end,
    })
}

/// 解析 URL 引用；只收 http/https。
pub(crate) fn url_reference(url_input: &str) -> Result<ReferenceBlock, String> {
    let url = url_input.trim();
    if !is_http_url(url) {
        return Err("网址要以 http:// 或 https:// 开头".to_string());
    }
    Ok(ReferenceBlock::Url {
        label: url_label(url),
        url: url.to_string(),
    })
}

/// 选段的标签：讲义 · 第 N 轮 · 第 a–b 行。
pub(crate) fn selection_label(turn: Option<u32>, span: Option<(usize, usize)>) -> String {
    let mut label = match turn {
        Some(turn) => format!("讲义 · 第 {turn} 轮"),
        None => "讲义".to_string(),
    };
    if let Some((start, end)) = span {
        if start == end {
            label.push_str(&format!(" · 第 {start} 行"));
        } else {
            label.push_str(&format!(" · 第 {start}–{end} 行"));
        }
    }
    label
}

/// 选段在 Markdown 源码里的行号（1 起，闭区间）。
pub(crate) fn line_span(source: &str, range: Range<usize>) -> Option<(usize, usize)> {
    if range.start > range.end || range.start > source.len() {
        return None;
    }
    let start = line_of(source, range.start)?;
    let end_offset = range.end.saturating_sub(1).max(range.start);
    let end = line_of(source, end_offset)?;
    Some((start, end))
}

/// 文件引用的人读标签。
pub(crate) fn file_label(path: &str, start: Option<u32>, end: Option<u32>) -> String {
    match (start, end) {
        (Some(start), Some(end)) if start != end => format!("文件 {path} · L{start}–{end}"),
        (Some(start), _) => format!("文件 {path} · L{start}"),
        _ => format!("文件 {path}"),
    }
}

/// URL 引用的人读标签（主机名足够认，完整地址在块体里）。
pub(crate) fn url_label(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    format!("网页 {host}")
}

/// 引用块的人读标签（三种块都有 `label`）。
pub(crate) fn block_label(block: &ReferenceBlock) -> &str {
    match block {
        ReferenceBlock::Selection { label, .. }
        | ReferenceBlock::File { label, .. }
        | ReferenceBlock::Url { label, .. } => label,
    }
}

/// 只认 http/https。
pub(crate) fn is_http_url(url: &str) -> bool {
    let url = url.trim();
    url.starts_with("http://") || url.starts_with("https://")
}

fn parse_lines(input: &str) -> Result<(Option<u32>, Option<u32>), String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok((None, None));
    }
    let cleaned = input
        .trim_start_matches(['L', 'l'])
        .replace(['–', '~'], "-");
    let (start, end) = match cleaned.split_once('-') {
        Some((start, end)) => (start.trim(), Some(end.trim())),
        None => (cleaned.trim(), None),
    };
    let start = parse_line(start)?;
    let end = match end {
        Some(end) if !end.is_empty() => parse_line(end)?,
        _ => start,
    };
    if start == 0 || end == 0 {
        return Err("行号从 1 起".to_string());
    }
    if end < start {
        return Err(format!("行区间反了：{start}-{end}"));
    }
    Ok((Some(start), Some(end)))
}

fn parse_line(input: &str) -> Result<u32, String> {
    input
        .trim()
        .trim_start_matches(['L', 'l'])
        .parse::<u32>()
        .map_err(|_| format!("行号「{input}」不是数字"))
}

fn line_of(source: &str, offset: usize) -> Option<usize> {
    let mut offset = offset.min(source.len());
    while offset > 0 && !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let prefix = source.get(..offset)?;
    Some(prefix.matches('\n').count() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_with_range() {
        let block = file_reference("src/main.rs", "10-20").unwrap();
        let ReferenceBlock::File {
            label,
            path,
            start,
            end,
        } = block
        else {
            panic!("应是文件引用");
        };
        assert_eq!(path, "src/main.rs");
        assert_eq!((start, end), (Some(10), Some(20)));
        assert_eq!(label, "文件 src/main.rs · L10–20");
    }

    #[test]
    fn file_accepts_l_prefix_and_single_line() {
        let block = file_reference("a.rs", "L7").unwrap();
        let ReferenceBlock::File { start, end, .. } = block else {
            panic!("应是文件引用");
        };
        assert_eq!((start, end), (Some(7), Some(7)));
    }

    #[test]
    fn file_without_lines_is_the_whole_file() {
        let block = file_reference("README.md", "").unwrap();
        let ReferenceBlock::File { label, .. } = block else {
            panic!("应是文件引用");
        };
        assert_eq!(label, "文件 README.md");
    }

    #[test]
    fn reversed_range_is_rejected() {
        assert!(file_reference("a.rs", "20-10").is_err());
    }

    #[test]
    fn empty_path_is_rejected() {
        assert!(file_reference("  ", "").is_err());
    }

    #[test]
    fn url_needs_http_scheme() {
        assert!(url_reference("https://example.com/x").is_ok());
        assert!(url_reference("example.com/x").is_err());
    }

    #[test]
    fn url_label_keeps_the_host() {
        assert_eq!(url_label("https://example.com/a/b"), "网页 example.com");
    }

    #[test]
    fn line_span_counts_lines_from_one() {
        let source = "第一行\n第二行\n第三行";
        let start = source.find("第二行").unwrap();
        let end = start + "第二行".len();
        assert_eq!(line_span(source, start..end), Some((2, 2)));
    }

    #[test]
    fn line_span_includes_the_last_selected_byte() {
        let source = "一\n二\n三";
        let start = source.find('二').unwrap();
        let end = source.find('三').unwrap();
        assert_eq!(line_span(source, start..end), Some((2, 2)));
    }

    #[test]
    fn selection_label_reads_like_a_place() {
        assert_eq!(
            selection_label(Some(3), Some((12, 14))),
            "讲义 · 第 3 轮 · 第 12–14 行"
        );
        assert_eq!(selection_label(None, None), "讲义");
    }
}
