//! 大纲文本 → 框架草稿（纯解析，可单测）。
//!
//! 支持三种写法，自动识别：
//! - Markdown 标题：`# 章` / `## 节`（有任一标题时按标题解析，忽略缩进）；
//! - 缩进列表：`- 章` / `  - 节` / `1. 条目` / 纯缩进行；
//! - 思维导图文件：OPML（`<outline text="...">`）与 FreeMind（`<node TEXT="...">`）。
//!
//! 解析只负责成树与报错；标题合法性、深度、label 唯一由
//! [`ariadne_agent::domain::validate_draft`] 收口。

use std::path::Path;

use ariadne_agent::domain::{validate_course_title, validate_draft, DraftNode, FrameworkDraft};
use roxmltree::Document;

/// 解析大纲文本（Markdown / 缩进）；`title` 为空时从单根/首行推断。
pub fn parse_outline(text: &str, title: &str) -> Result<FrameworkDraft, String> {
    let forest = if has_headings(text) {
        parse_headings(text)?
    } else {
        parse_indents(text)?
    };
    finish_forest(forest, title)
}

/// 按内容自动识别：以 `<` 开头按 OPML/FreeMind 解析，否则按文本大纲。
///
/// UI 的文件导入用它；`.md` / `.txt` / `.opml` / `.mm` 都走这里。
pub fn parse_outline_document(text: &str, title: &str) -> Result<FrameworkDraft, String> {
    if text.trim_start().starts_with('<') {
        let forest = parse_xml(text)?;
        return finish_forest(forest, title);
    }
    parse_outline(text, title)
}

/// 从文件解析：`.xmind` 按 zip 解析；其余按文本（Markdown / OPML / FreeMind）。
pub fn parse_outline_file(path: &Path, title: &str) -> Result<FrameworkDraft, String> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if extension == "xmind" {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("读 XMind 文件失败（{}）: {e}", path.display()))?;
        let forest = super::xmind::parse(&bytes)?;
        return finish_forest(forest, title);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读大纲文件失败（{}）: {e}", path.display()))?;
    parse_outline_document(&text, title)
}

fn finish_forest(forest: Vec<DraftNode>, title: &str) -> Result<FrameworkDraft, String> {
    if forest.is_empty() {
        return Err(
            "大纲是空的：至少给一个节点（Markdown 标题 / 缩进列表 / OPML / FreeMind）".to_string(),
        );
    }
    let title = resolve_title(title, &forest)?;
    let root = if forest.len() == 1 {
        forest.into_iter().next().expect("forest has one node")
    } else {
        DraftNode {
            label: title.clone(),
            children: forest,
        }
    };
    validate_draft(FrameworkDraft {
        title,
        root,
        notes: String::new(),
    })
}

/// OPML / FreeMind：找第一个 `outline` 或 `node` 元素，按同名子元素递归。
fn parse_xml(text: &str) -> Result<Vec<DraftNode>, String> {
    let doc = Document::parse(text).map_err(|e| format!("思维导图文件不是合法 XML: {e}"))?;
    let root = doc.root_element();
    let tag = if has_descendant(root, "outline") {
        "outline"
    } else if has_descendant(root, "node") {
        "node"
    } else {
        return Err("文件里没有 outline / node 节点（支持 OPML、FreeMind）".to_string());
    };
    let tops: Vec<roxmltree::Node<'_, '_>> = if root.tag_name().name() == tag {
        vec![root]
    } else {
        root.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == tag)
            .filter(|n| {
                n.parent()
                    .is_none_or(|parent| parent.tag_name().name() != tag)
            })
            .collect()
    };
    let mut out = Vec::new();
    for node in tops {
        out.push(xml_node(node, tag));
    }
    Ok(out)
}

fn has_descendant(root: roxmltree::Node<'_, '_>, tag: &str) -> bool {
    root.descendants()
        .any(|n| n.is_element() && n.tag_name().name() == tag)
}

fn xml_node(node: roxmltree::Node<'_, '_>, tag: &str) -> DraftNode {
    let label = node
        .attribute("text")
        .or_else(|| node.attribute("TEXT"))
        .or_else(|| node.attribute("title"))
        .unwrap_or("")
        .trim()
        .to_string();
    let children = node
        .children()
        .filter(|child| child.is_element() && child.tag_name().name() == tag)
        .map(|child| xml_node(child, tag))
        .collect();
    DraftNode { label, children }
}

fn resolve_title(raw: &str, forest: &[DraftNode]) -> Result<String, String> {
    let raw = raw.trim();
    if !raw.is_empty() {
        return validate_course_title(raw);
    }
    if forest.len() == 1 {
        if let Ok(title) = validate_course_title(&forest[0].label) {
            return Ok(title);
        }
    }
    Ok("新课程".to_string())
}

fn has_headings(text: &str) -> bool {
    text.lines().any(|line| heading_of(line).is_some())
}

/// `# 标题` → `(level, text)`；不是标题返回 `None`。
fn heading_of(line: &str) -> Option<(usize, String)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = trimmed[hashes..].trim_start();
    if rest.len() == trimmed[hashes..].len() {
        // `#` 后必须跟空白（`C#` 之类不是标题）
        return None;
    }
    let text = rest.trim();
    (!text.is_empty()).then(|| (hashes, text.to_string()))
}

fn parse_headings(text: &str) -> Result<Vec<DraftNode>, String> {
    let mut roots: Vec<DraftNode> = Vec::new();
    // (标题级别, 节点路径)；用路径下钻，避免持有 &mut 的借用冲突。
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut seen: Vec<(String, usize)> = Vec::new();

    for (line_no, line) in text.lines().enumerate() {
        let Some((level, raw)) = heading_of(line) else {
            continue;
        };
        let label = clean_label(&raw);
        if label.is_empty() {
            continue;
        }
        check_duplicate(&mut seen, &label, line_no + 1)?;
        while stack.last().is_some_and(|(l, _)| *l >= level) {
            stack.pop();
        }
        let node = DraftNode {
            label,
            children: Vec::new(),
        };
        match stack.last().map(|(_, path)| path.clone()) {
            None => {
                roots.push(node);
                stack.push((level, vec![roots.len() - 1]));
            }
            Some(parent_path) => {
                let parent = node_at_mut(&mut roots, &parent_path)
                    .ok_or_else(|| format!("第 {} 行父节点解析失败", line_no + 1))?;
                parent.children.push(node);
                let mut path = parent_path;
                path.push(parent.children.len() - 1);
                stack.push((level, path));
            }
        }
    }
    Ok(roots)
}

fn node_at_mut<'a>(roots: &'a mut [DraftNode], path: &[usize]) -> Option<&'a mut DraftNode> {
    let (first, rest) = path.split_first()?;
    let node = roots.get_mut(*first)?;
    if rest.is_empty() {
        Some(node)
    } else {
        node_at_mut(&mut node.children, rest)
    }
}

fn parse_indents(text: &str) -> Result<Vec<DraftNode>, String> {
    let mut roots: Vec<DraftNode> = Vec::new();
    // (缩进宽度, 路径)
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut seen: Vec<(String, usize)> = Vec::new();

    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let indent = indent_width(line);
        let Some(label) = strip_bullet(line.trim()) else {
            continue;
        };
        let label = clean_label(label);
        if label.is_empty() {
            continue;
        }
        check_duplicate(&mut seen, &label, line_no + 1)?;
        while stack.last().is_some_and(|(w, _)| *w >= indent) {
            stack.pop();
        }
        let node = DraftNode {
            label,
            children: Vec::new(),
        };
        match stack.last().map(|(_, path)| path.clone()) {
            None => {
                roots.push(node);
                stack.push((indent, vec![roots.len() - 1]));
            }
            Some(parent_path) => {
                let parent = node_at_mut(&mut roots, &parent_path)
                    .ok_or_else(|| format!("第 {} 行父节点解析失败", line_no + 1))?;
                parent.children.push(node);
                let mut path = parent_path;
                path.push(parent.children.len() - 1);
                stack.push((indent, path));
            }
        }
    }
    Ok(roots)
}

fn indent_width(line: &str) -> usize {
    let mut width = 0;
    for ch in line.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => width += 4,
            _ => break,
        }
    }
    width
}

/// 去项目符号 / 有序列表 / 复选框；不是列表行时原样返回。
fn strip_bullet(line: &str) -> Option<&str> {
    if line.is_empty() {
        return None;
    }
    let rest = ["- ", "* ", "+ ", "• "]
        .iter()
        .find_map(|marker| line.strip_prefix(marker))
        .or_else(|| strip_ordered(line))
        .unwrap_or(line);
    let rest = rest
        .strip_prefix("[ ] ")
        .or_else(|| rest.strip_prefix("[x] "))
        .unwrap_or(rest);
    Some(rest)
}

fn strip_ordered(line: &str) -> Option<&str> {
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    let rest = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?;
    rest.strip_prefix(' ')
}

/// 去首尾空白、首尾加粗标记；不改变内部内容。
fn clean_label(raw: &str) -> String {
    let mut label = raw.trim();
    for marker in ["**", "__", "`"] {
        if label.len() > marker.len() * 2 && label.starts_with(marker) && label.ends_with(marker) {
            label = &label[marker.len()..label.len() - marker.len()];
        }
    }
    label.trim().to_string()
}

fn check_duplicate(
    seen: &mut Vec<(String, usize)>,
    label: &str,
    line: usize,
) -> Result<(), String> {
    if let Some((_, first)) = seen.iter().find(|(name, _)| name == label) {
        return Err(format!(
            "节点名重复：「{label}」（第 {first} 行与第 {line} 行；节点名是唯一锚点键）"
        ));
    }
    seen.push((label.to_string(), line));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_indented_bullets() {
        let text = "- 异步编程\n  - 事件循环\n  - 协程\n    - async/await\n";
        let draft = parse_outline(text, "Python 异步").unwrap();
        assert_eq!(draft.root.label, "异步编程");
        assert_eq!(draft.root.children.len(), 2);
        assert_eq!(draft.root.children[1].children[0].label, "async/await");
        assert_eq!(draft.branch_count(), 2);
    }

    #[test]
    fn multiple_top_level_items_get_a_synthetic_root() {
        let text = "- 异步编程\n  - 协程\n- 运行时\n";
        let draft = parse_outline(text, "Python 异步").unwrap();
        assert_eq!(draft.root.label, "Python 异步");
        assert_eq!(draft.root.children[0].label, "异步编程");
        assert_eq!(draft.root.children[1].label, "运行时");
    }

    #[test]
    fn parses_numbered_and_checkbox_lists() {
        let text = "1. 第一章\n   1. 第一节\n- [ ] 待办\n";
        let draft = parse_outline(text, "课程").unwrap();
        assert_eq!(draft.root.children[0].label, "第一章");
        assert_eq!(draft.root.children[0].children[0].label, "第一节");
        assert_eq!(draft.root.children[1].label, "待办");
    }

    #[test]
    fn parses_markdown_headings_and_ignores_body() {
        let text = "# 总览\n正文随便写\n## 一\n### 1.1\n## 二\n";
        let draft = parse_outline(text, "课程").unwrap();
        assert_eq!(draft.root.label, "总览");
        assert_eq!(draft.root.children[0].label, "一");
        assert_eq!(draft.root.children[0].children[0].label, "1.1");
        assert_eq!(draft.root.children[1].label, "二");
    }

    #[test]
    fn headings_win_over_indentation() {
        let text = "  # 根\n    - 不是列表\n## 章\n";
        let draft = parse_outline(text, "课程").unwrap();
        assert_eq!(draft.root.label, "根");
        assert_eq!(draft.root.children[0].label, "章");
    }

    #[test]
    fn forest_gets_a_synthetic_root() {
        let text = "- 甲\n- 乙\n";
        let draft = parse_outline(text, "课程").unwrap();
        assert_eq!(draft.root.label, "课程");
        assert_eq!(draft.root.children.len(), 2);
    }

    #[test]
    fn duplicate_labels_report_both_lines() {
        let text = "- 甲\n- 甲\n";
        let error = parse_outline(text, "课程").unwrap_err();
        assert!(error.contains("第 1 行"));
        assert!(error.contains("第 2 行"));
    }

    #[test]
    fn empty_outline_is_rejected() {
        assert!(parse_outline("   \n", "课程").is_err());
    }

    #[test]
    fn title_falls_back_to_root_or_default() {
        let draft = parse_outline("- 异步编程\n", "").unwrap();
        assert_eq!(draft.title, "异步编程");
        let draft = parse_outline("- 甲\n- 乙\n", "").unwrap();
        assert_eq!(draft.title, "新课程");
    }

    #[test]
    fn parses_opml_outline() {
        let text = r#"<opml version="2.0"><body>
            <outline text="异步编程">
                <outline text="事件循环"/>
                <outline text="协程"><outline text="async/await"/></outline>
            </outline>
        </body></opml>"#;
        let draft = parse_outline_document(text, "Python 异步").unwrap();
        assert_eq!(draft.root.label, "异步编程");
        assert_eq!(draft.root.children[1].children[0].label, "async/await");
    }

    #[test]
    fn parses_freemind_node_tree() {
        let text = r#"<?xml version="1.0"?><map version="1.0.1">
            <node TEXT="异步编程">
                <node TEXT="事件循环"/>
                <node TEXT="协程"/>
            </node>
        </map>"#;
        let draft = parse_outline_document(text, "Python 异步").unwrap();
        assert_eq!(draft.root.label, "异步编程");
        assert_eq!(draft.root.children.len(), 2);
        assert_eq!(draft.root.children[1].label, "协程");
    }
}
