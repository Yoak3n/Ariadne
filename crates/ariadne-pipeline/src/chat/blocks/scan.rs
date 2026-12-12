//! 行扫描原语：原文切行、Markdown 代码围栏、行首 `:::` 指令识别。

/// 一行原文：字节区间（含换行）与去掉行尾的内容。
pub(super) struct Line<'a> {
    pub(super) byte_start: usize,
    pub(super) byte_end: usize,
    pub(super) content: &'a str,
}

pub(super) fn split_lines(source: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (index, byte) in source.bytes().enumerate() {
        if byte != b'\n' {
            continue;
        }
        let content_end = if index > start && source.as_bytes()[index - 1] == b'\r' {
            index - 1
        } else {
            index
        };
        lines.push(Line {
            byte_start: start,
            byte_end: index + 1,
            content: &source[start..content_end],
        });
        start = index + 1;
    }
    if start < source.len() {
        let content_end = if source.as_bytes().last() == Some(&b'\r') {
            source.len() - 1
        } else {
            source.len()
        };
        lines.push(Line {
            byte_start: start,
            byte_end: source.len(),
            content: &source[start..content_end],
        });
    }
    lines
}

/// 普通 Markdown 代码围栏（``` / ~~~，允许不超过 3 个前导空格）。
#[derive(Clone, Copy)]
pub(super) struct Fence {
    mark: u8,
    len: usize,
}

impl Fence {
    pub(super) fn open(content: &str) -> Option<Self> {
        let trimmed = content.trim_start();
        if content.len() - trimmed.len() > 3 {
            return None;
        }
        let mark = *trimmed.as_bytes().first()?;
        if mark != b'`' && mark != b'~' {
            return None;
        }
        let len = trimmed.bytes().take_while(|byte| *byte == mark).count();
        (len >= 3).then_some(Self { mark, len })
    }

    pub(super) fn is_close(&self, content: &str) -> bool {
        let trimmed = content.trim_start();
        if content.len() - trimmed.len() > 3 {
            return false;
        }
        let run = trimmed
            .bytes()
            .take_while(|byte| *byte == self.mark)
            .count();
        run >= self.len && trimmed[run..].trim().is_empty()
    }
}

/// 行首指令：关闭行或 `type [attr]`。
pub(super) enum Header<'a> {
    Close,
    Open {
        kind: &'a str,
        attr: Option<&'a str>,
    },
}

pub(super) fn directive(content: &str) -> Option<Header<'_>> {
    let rest = content.strip_prefix(":::")?;
    let rest = rest.trim();
    if rest.is_empty() {
        return Some(Header::Close);
    }
    let (kind, attr) = match rest.split_once(char::is_whitespace) {
        Some((kind, attr)) => (kind, Some(attr.trim()).filter(|attr| !attr.is_empty())),
        None => (rest, None),
    };
    Some(Header::Open { kind, attr })
}
