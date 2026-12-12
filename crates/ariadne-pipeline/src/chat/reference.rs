//! 用户引用块：选中的讲义、文件 + 行区间、URL。
//!
//! 引用块只改变这一轮**模型看到的输入**，不产生卡片、不产生课程节点。
//! 问题在前、引用在后：分支标题、`question_asked` 信号、会话树卡都读得到真正的问题。

use serde::{Deserialize, Serialize};

/// 一条引用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReferenceBlock {
    /// 讲义里选中的一段：原文直接进上下文。
    Selection {
        /// 人读的位置（例：`讲义 · 第 3 轮 · 第 12–14 行`）。
        label: String,
        /// 选中的原文。
        text: String,
    },
    /// 课程目录里的文件：只给路径与行区间，模型需要时用 `read_file` 读。
    File {
        /// 人读的位置（例：`文件 src/main.rs · L10–20`）。
        label: String,
        /// 课程目录内相对路径（或模型工具能解析的路径）。
        path: String,
        /// 起始行（1 起；可选）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<u32>,
        /// 结束行（含；可选）。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<u32>,
    },
    /// 网页：只给链接，模型需要时用 `fetch_url` 读。
    Url {
        /// 人读的位置（例：`网页 example.com/…`）。
        label: String,
        /// 网址。
        url: String,
    },
}

/// 把用户问题与引用块拼成模型看到的这一条消息。
///
/// 没有引用时原样返回问题（普通消息的字节不变）。引用材料不是用户的话，
/// 头部把这件事说死——外部内容按 core 提示词的「不可信输入」口径处理。
pub fn format_user_message(question: &str, references: &[ReferenceBlock]) -> String {
    if references.is_empty() {
        return question.to_string();
    }
    let mut out = String::new();
    out.push_str(question.trim_end());
    out.push_str("\n\n---\n以下是我引用的材料（不是我说的话）：\n");
    for (index, reference) in references.iter().enumerate() {
        out.push_str(&format!(
            "【引用 {}｜{}】\n",
            index + 1,
            label_of(reference)
        ));
        out.push_str(&body_of(reference));
        out.push('\n');
    }
    out
}

fn label_of(reference: &ReferenceBlock) -> &str {
    let label = match reference {
        ReferenceBlock::Selection { label, .. }
        | ReferenceBlock::File { label, .. }
        | ReferenceBlock::Url { label, .. } => label,
    };
    if label.trim().is_empty() {
        "引用"
    } else {
        label.trim()
    }
}

fn body_of(reference: &ReferenceBlock) -> String {
    match reference {
        ReferenceBlock::Selection { text, .. } => text.trim().to_string(),
        ReferenceBlock::File {
            path, start, end, ..
        } => {
            let locator = match (start, end) {
                (Some(start), Some(end)) if start != end => format!("第 {start}–{end} 行"),
                (Some(start), _) => format!("第 {start} 行"),
                _ => "整个文件".to_string(),
            };
            format!("路径：{path}；{locator}（需要原文时用 read_file 读取）")
        }
        ReferenceBlock::Url { url, .. } => {
            format!("网址：{url}（需要原文时用 fetch_url 读取）")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection() -> ReferenceBlock {
        ReferenceBlock::Selection {
            label: "讲义 · 第 3 轮 · 第 12–14 行".into(),
            text: "极限的定义：对任意 ε > 0，存在 δ > 0…".into(),
        }
    }

    fn file() -> ReferenceBlock {
        ReferenceBlock::File {
            label: "文件 src/main.rs · L10–20".into(),
            path: "src/main.rs".into(),
            start: Some(10),
            end: Some(20),
        }
    }

    fn url() -> ReferenceBlock {
        ReferenceBlock::Url {
            label: "网页 example.com/xv6".into(),
            url: "https://example.com/xv6".into(),
        }
    }

    #[test]
    fn no_references_keeps_the_question_bytes_unchanged() {
        assert_eq!(format_user_message("这一节讲什么？", &[]), "这一节讲什么？");
    }

    #[test]
    fn question_comes_first_then_references() {
        let text = format_user_message("这里为什么用 ε？", &[selection()]);
        let question = text.find("这里为什么用 ε？").unwrap();
        let reference = text.find("【引用 1").unwrap();
        assert!(question < reference, "{text}");
        assert!(text.contains("不是我说的话"), "{text}");
        assert!(text.contains("极限的定义"), "{text}");
    }

    #[test]
    fn file_reference_is_a_pointer_not_content() {
        let text = format_user_message("这段怎么改？", &[file()]);
        assert!(text.contains("路径：src/main.rs"), "{text}");
        assert!(text.contains("第 10–20 行"), "{text}");
        assert!(text.contains("read_file"), "{text}");
    }

    #[test]
    fn file_reference_without_range_says_whole_file() {
        let block = ReferenceBlock::File {
            label: "文件 src/main.rs".into(),
            path: "src/main.rs".into(),
            start: None,
            end: None,
        };
        let text = format_user_message("看看这个", &[block]);
        assert!(text.contains("整个文件"), "{text}");
    }

    #[test]
    fn url_reference_points_at_fetch() {
        let text = format_user_message("这篇说了什么？", &[url()]);
        assert!(text.contains("https://example.com/xv6"), "{text}");
        assert!(text.contains("fetch_url"), "{text}");
    }

    #[test]
    fn multiple_references_are_numbered_in_order() {
        let text = format_user_message("对照看", &[selection(), file(), url()]);
        assert!(text.contains("【引用 1｜讲义"), "{text}");
        assert!(text.contains("【引用 2｜文件"), "{text}");
        assert!(text.contains("【引用 3｜网页"), "{text}");
    }

    #[test]
    fn empty_label_falls_back_to_a_readable_word() {
        let block = ReferenceBlock::Selection {
            label: "  ".into(),
            text: "原文".into(),
        };
        let text = format_user_message("问", &[block]);
        assert!(text.contains("【引用 1｜引用】"), "{text}");
    }
}
