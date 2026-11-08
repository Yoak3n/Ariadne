//! 极简 HTML 处理：正文提取 + 链接抽取。
//!
//! 刻意不引入重量级解析器：够用即可（去脚本/样式/标签、块级标签转换行、少量实体解码）。

/// 去掉标签与脚本/样式，返回可读纯文本。
pub fn to_text(html: &str) -> String {
    let without_script = remove_element(html, "script");
    let without_style = remove_element(&without_script, "style");
    let without_comments = remove_comments(&without_style);
    let stripped = strip_tags(&without_comments);
    let decoded = decode_entities(&stripped);
    normalize_blank_lines(&decoded)
}

/// 抽取 `href` 链接并按 `base` 解析为绝对 URL（去重、保序，剔除静态资源）。
pub fn extract_links(html: &str, base: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut search_from = 0;
    while let Some(relative) = lower[search_from..].find("href") {
        let at = search_from + relative;
        search_from = at + 4;
        let mut index = search_from;
        while index < html.len() && html.as_bytes()[index].is_ascii_whitespace() {
            index += 1;
        }
        if !html.is_char_boundary(index) || html.as_bytes().get(index) != Some(&b'=') {
            continue;
        }
        index += 1;
        while index < html.len() && html.as_bytes()[index].is_ascii_whitespace() {
            index += 1;
        }
        if !html.is_char_boundary(index) {
            continue;
        }
        let Some(&first) = html.as_bytes().get(index) else {
            break;
        };
        let (raw, end) = if first == b'"' || first == b'\'' {
            let start = index + 1;
            match html.as_bytes()[start..]
                .iter()
                .position(|&byte| byte == first)
            {
                Some(len) => (html[start..start + len].to_string(), start + len + 1),
                None => continue,
            }
        } else {
            let start = index;
            let end = html[start..]
                .find(|c: char| c.is_whitespace() || c == '>')
                .map(|position| start + position)
                .unwrap_or(html.len());
            (html[start..end].to_string(), end)
        };
        if end > search_from {
            search_from = end;
        }
        if let Some(resolved) = resolve(base, &raw) {
            if !is_asset(&resolved) && !out.contains(&resolved) {
                out.push(resolved);
            }
        }
    }
    out
}

/// 去掉 `<tag ...>...</tag>` 整段（含内容），大小写不敏感。
fn remove_element(html: &str, tag: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}");
    let mut out = String::new();
    let mut cursor = 0;
    while let Some(relative) = lower[cursor..].find(&open) {
        let start = cursor + relative;
        out.push_str(&html[cursor..start]);
        let Some(open_end_relative) = lower[start..].find('>') else {
            break;
        };
        let open_end = start + open_end_relative + 1;
        let self_closing = html[start..open_end]
            .trim_end_matches('>')
            .trim_end()
            .ends_with('/');
        if self_closing {
            cursor = open_end;
            continue;
        }
        let Some(close_relative) = lower[open_end..].find(&close) else {
            cursor = html.len();
            break;
        };
        let close_start = open_end + close_relative;
        let Some(close_end_relative) = lower[close_start..].find('>') else {
            break;
        };
        cursor = close_start + close_end_relative + 1;
    }
    out.push_str(&html[cursor..]);
    out
}

/// 去掉 `<!-- ... -->` 注释。
fn remove_comments(html: &str) -> String {
    let mut out = String::new();
    let mut cursor = 0;
    while let Some(relative) = html[cursor..].find("<!--") {
        let start = cursor + relative;
        out.push_str(&html[cursor..start]);
        match html[start..].find("-->") {
            Some(end_relative) => cursor = start + end_relative + 3,
            None => {
                cursor = html.len();
                break;
            }
        }
    }
    out.push_str(&html[cursor..]);
    out
}

/// 去标签：块级标签转换为换行，其余丢弃。
fn strip_tags(html: &str) -> String {
    const BREAK_TAGS: &[&str] = &[
        "br",
        "hr",
        "p",
        "div",
        "li",
        "tr",
        "table",
        "section",
        "article",
        "header",
        "footer",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "blockquote",
        "pre",
    ];
    let mut out = String::new();
    let mut cursor = 0;
    while let Some(relative) = html[cursor..].find('<') {
        let start = cursor + relative;
        out.push_str(&html[cursor..start]);
        let Some(end_relative) = html[start..].find('>') else {
            out.push_str(&html[start..]);
            cursor = html.len();
            break;
        };
        let end = start + end_relative + 1;
        let tag = html[start + 1..end - 1]
            .trim()
            .trim_start_matches('/')
            .to_ascii_lowercase();
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if BREAK_TAGS.contains(&name.as_str()) {
            out.push('\n');
        }
        cursor = end;
    }
    out.push_str(&html[cursor..]);
    out
}

/// 解码常见实体与数字实体。
/// 解码常见 HTML/XML 实体（`&amp;`、`&lt;`、数字实体等）。
///
/// 公开给文档抽取复用：docx / pptx 的 XML 文本节点与 HTML 一样需要实体解码。
pub fn decode_entities(input: &str) -> String {
    let mut out = String::new();
    let mut cursor = 0;
    while let Some(relative) = input[cursor..].find('&') {
        let start = cursor + relative;
        out.push_str(&input[cursor..start]);
        let Some(end_relative) = input[start..].find(';') else {
            out.push_str(&input[start..]);
            cursor = input.len();
            break;
        };
        let entity = &input[start..start + end_relative + 1];
        if entity.len() > 12 {
            out.push_str(entity);
        } else if let Some(decoded) = decode_entity(entity) {
            out.push(decoded);
        } else {
            out.push_str(entity);
        }
        cursor = start + end_relative + 1;
    }
    out.push_str(&input[cursor..]);
    out
}

/// 单个实体解码。
fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "&amp;" => Some('&'),
        "&lt;" => Some('<'),
        "&gt;" => Some('>'),
        "&quot;" => Some('"'),
        "&#39;" | "&apos;" => Some('\''),
        "&nbsp;" => Some(' '),
        _ => {
            let body = entity.strip_prefix("&#")?.strip_suffix(';')?;
            let code = if let Some(hex) = body.strip_prefix('x').or_else(|| body.strip_prefix('X'))
            {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                body.parse().ok()?
            };
            char::from_u32(code)
        }
    }
}

/// 行内去空白 + 折叠连续空行。
fn normalize_blank_lines(input: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut previous_blank = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if previous_blank || out.is_empty() {
                continue;
            }
            previous_blank = true;
        } else {
            previous_blank = false;
        }
        out.push(trimmed);
    }
    out.join("\n")
}

/// 相对链接 → 绝对 URL（只保留 http/https）。
fn resolve(base: &str, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with('#') {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if ["javascript:", "mailto:", "data:", "tel:", "about:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return None;
    }
    let base_url = url::Url::parse(base).ok()?;
    let joined = base_url.join(raw).ok()?;
    match joined.scheme() {
        "http" | "https" => Some(joined.to_string()),
        _ => None,
    }
}

/// 静态资源扩展名：抓了也抽不出正文，还占 crawl 的页数预算（PDF/EPUB 同理——管线吃不下）。
const ASSET_EXTS: &[&str] = &[
    "css", "js", "mjs", "map", "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "ico", "woff",
    "woff2", "ttf", "eot", "otf", "mp4", "mp3", "webm", "wav", "zip", "tar", "gz", "7z", "rar",
    "dmg", "exe", "apk", "pdf", "epub", "doc", "docx",
];

/// 路径末段带静态资源扩展名（样式/脚本/字体/图片/媒体/归档/二进制文档）。
fn is_asset(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    let Some(last) = parsed.path().rsplit('/').next() else {
        return false;
    };
    let Some((_, ext)) = last.rsplit_once('.') else {
        return false;
    };
    ASSET_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_text_and_drops_scripts() {
        let html = "<html><head><style>p{}</style><script>var x=1;</script></head>\
                    <body><h1>标题</h1><p>第一段 &amp; 第二句</p></body></html>";
        let text = to_text(html);
        assert!(text.contains("标题"));
        assert!(text.contains("第一段 & 第二句"));
        assert!(!text.contains("var x=1"));
        assert!(!text.contains("p{}"));
    }

    #[test]
    fn extracts_absolute_links() {
        let html = r##"<a href="/a">A</a><a href="https://x.test/b">B</a><a href="#c">C</a>"##;
        let links = extract_links(html, "https://site.test/root/");
        assert_eq!(links, vec!["https://site.test/a", "https://x.test/b"]);
    }

    #[test]
    fn static_assets_are_not_links() {
        // `<link rel=stylesheet>` 也是 href，最容易被误当可导航页面
        let html = concat!(
            r##"<link rel="stylesheet" href="/static/site.css">"##,
            r##"<a href="/docs/page-2">下一页</a>"##,
            r##"<a href="/book.pdf">整本下载</a>"##,
            r##"<a href="/docs/v1.2">版本页</a>"##,
        );
        let links = extract_links(html, "https://site.test/");
        assert_eq!(
            links,
            vec![
                "https://site.test/docs/page-2",
                "https://site.test/docs/v1.2"
            ]
        );
    }
}
