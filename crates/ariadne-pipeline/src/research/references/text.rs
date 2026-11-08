//! 参考资料文本的小工具：规范化、截断、单行预览。
//!
//! 抽取（PDF / Office）与摄取（长文本 / 网页）共用同一套口径，避免两处行为漂移。

/// 规范化换行与空行（不碰行内空白，Markdown 代码块保持原样）。
pub(super) fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut blanks = 0usize;
    for line in input.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blanks += 1;
            if blanks > 1 {
                continue;
            }
            out.push('\n');
        } else {
            blanks = 0;
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

/// 按字符截断（不切坏 UTF-8），截断时补一句说明。
pub(super) fn truncate(text: String, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        return (text, false);
    }
    let cut: String = text.chars().take(max).collect();
    (format!("{cut}\n\n…（正文超过 {max} 字符，已截断）"), true)
}

/// 多行文本压成一段预览（任务消息 / 索引不因换行散架）。
pub(super) fn preview(text: &str, max: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max {
        collapsed
    } else {
        let head: String = collapsed.chars().take(max).collect();
        format!("{head}…")
    }
}
