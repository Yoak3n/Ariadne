//! 生成中的过程活动：思考段与工具往返按**到达顺序**排成一条时间线。
//!
//! 这是等待期的显示，不是事实源：轮末清空，真卡片由会话投影接手。
//! 纯数据结构 + 纯函数（归并 / 截断），不碰 gpui。

use ariadne_pipeline::run::Activity;

/// 一段思考最多留这么多字符（尾部保留）。
///
/// 等待期要看的是「它正在想什么」，不是全文——全文在轮末投影的「过程」明细里。
const THINKING_CAP: usize = 6000;
/// 工具条目上限：超长轮次只留最近这些（配对只看最近的调用，足够展示）。
const TOOL_CAP: usize = 200;

/// 生成中的过程活动。
///
/// 思考与工具排在同一条时间线上，顺序就是到达顺序；不能分开存——
/// 上一轮思考一旦和工具清单分家，渲染时必然整体排在工具上方，
/// 之后的思考就压到了已经跑完的工具结果上面。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct LiveActivity {
    /// 按时间顺序：思考段与工具往返交错。
    pub items: Vec<LiveItem>,
}

/// 一条过程条目。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LiveItem {
    /// 一段思考（同一步的增量连续追加）。
    Thinking(String),
    /// 一次工具往返。
    Tool(ToolRun),
}

/// 一次工具调用在等待期的状态。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ToolRun {
    /// 调用 id（结束事件靠它配对）。
    pub id: String,
    /// 工具名。
    pub name: String,
    /// 参数预览（管线已截断）。
    pub arguments: String,
    /// 模型写的一句人话（`note` 参数）。
    pub note: Option<String>,
    /// `None` = 还在跑；`Some(true/false)` = 成功/失败。
    pub ok: Option<bool>,
}

impl LiveActivity {
    /// 归并一条活动。
    pub(crate) fn apply(&mut self, activity: &Activity) {
        match activity {
            Activity::Thinking { text } => {
                if text.is_empty() {
                    return;
                }
                match self.items.last_mut() {
                    Some(LiveItem::Thinking(thinking)) => {
                        thinking.push_str(text);
                        truncate_head(thinking, THINKING_CAP);
                    }
                    // 换了工具之后再来思考 = 新的一轮：旧段整段丢弃，
                    // 等待期只看「它现在在想什么」。
                    _ => {
                        self.items
                            .retain(|item| !matches!(item, LiveItem::Thinking(_)));
                        let mut text = text.clone();
                        truncate_head(&mut text, THINKING_CAP);
                        self.items.push(LiveItem::Thinking(text));
                    }
                }
            }
            Activity::ToolStart {
                id,
                name,
                arguments,
                note,
            } => {
                self.items.push(LiveItem::Tool(ToolRun {
                    id: id.clone(),
                    name: name.clone(),
                    arguments: arguments.clone(),
                    note: note.clone(),
                    ok: None,
                }));
                // 超上限只丢最旧的工具行（思考段不占这个名额）。
                if self.tool_count() > TOOL_CAP {
                    if let Some(index) = self
                        .items
                        .iter()
                        .position(|item| matches!(item, LiveItem::Tool(_)))
                    {
                        self.items.remove(index);
                    }
                }
            }
            Activity::ToolDone { id, ok } => {
                // 从尾部找：同名工具可能并发，最近的调用才是刚结束的那条。
                if let Some(LiveItem::Tool(tool)) = self
                    .items
                    .iter_mut()
                    .rev()
                    .find(|item| matches!(item, LiveItem::Tool(tool) if &tool.id == id))
                {
                    tool.ok = Some(*ok);
                }
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.iter().all(|item| match item {
            LiveItem::Thinking(text) => text.trim().is_empty(),
            LiveItem::Tool(_) => false,
        })
    }

    /// 内容量：滚动跟随据此判断有没有长出新东西。
    pub(crate) fn len(&self) -> usize {
        self.items
            .iter()
            .map(|item| match item {
                LiveItem::Thinking(text) => text.len(),
                LiveItem::Tool(_) => 1,
            })
            .sum()
    }

    fn tool_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| matches!(item, LiveItem::Tool(_)))
            .count()
    }
}

/// 只留末尾 `cap` 个字符（超了加一个省略号，提示前面还有）。
fn truncate_head(text: &mut String, cap: usize) {
    let count = text.chars().count();
    if count <= cap {
        return;
    }
    let tail: String = text.chars().skip(count - cap).collect();
    *text = format!("…{tail}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_start(id: &str, name: &str) -> Activity {
        Activity::ToolStart {
            id: id.into(),
            name: name.into(),
            arguments: "{\"path\":\"a.rs\"}".into(),
            note: None,
        }
    }

    fn thinking(text: &str) -> Activity {
        Activity::Thinking { text: text.into() }
    }

    /// note 跟着工具条目走，结束时也不丢。
    #[test]
    fn tool_note_is_kept_across_done() {
        let mut activity = LiveActivity::default();
        activity.apply(&Activity::ToolStart {
            id: "c1".into(),
            name: "read_file".into(),
            arguments: "{}".into(),
            note: Some("正在读入口文件".into()),
        });
        activity.apply(&Activity::ToolDone {
            id: "c1".into(),
            ok: true,
        });
        let LiveItem::Tool(tool) = &activity.items[0] else {
            panic!("应是工具条目");
        };
        assert_eq!(tool.note.as_deref(), Some("正在读入口文件"));
        assert_eq!(tool.ok, Some(true));
    }

    /// 同一轮的思考增量按序接成一段；超限只留尾部。
    #[test]
    fn thinking_accumulates_and_keeps_the_tail() {
        let mut activity = LiveActivity::default();
        activity.apply(&thinking("先看目录"));
        activity.apply(&thinking("，再读文件"));
        assert_eq!(
            activity.items,
            vec![LiveItem::Thinking("先看目录，再读文件".into())]
        );

        let mut long = "前".repeat(THINKING_CAP);
        long.push_str("尾部");
        let mut capped = LiveActivity::default();
        capped.apply(&thinking(&long));
        let LiveItem::Thinking(kept) = &capped.items[0] else {
            panic!("应是一段思考");
        };
        assert_eq!(
            kept.chars().count(),
            THINKING_CAP + 1,
            "省略号 + 尾部 cap 字符"
        );
        assert!(kept.starts_with('…'));
        assert!(kept.ends_with("尾部"));
    }

    /// 工具之后的思考是新的一轮：排在工具下方，旧思考整段丢弃。
    #[test]
    fn new_thinking_after_tools_replaces_the_old_segment() {
        let mut activity = LiveActivity::default();
        activity.apply(&thinking("先看目录"));
        activity.apply(&tool_start("c1", "list_dir"));
        activity.apply(&Activity::ToolDone {
            id: "c1".into(),
            ok: true,
        });
        activity.apply(&thinking("目录有了，读文件"));

        let kinds: Vec<&str> = activity
            .items
            .iter()
            .map(|item| match item {
                LiveItem::Thinking(_) => "thinking",
                LiveItem::Tool(_) => "tool",
            })
            .collect();
        assert_eq!(kinds, vec!["tool", "thinking"], "顺序即到达顺序");
        assert!(!activity
            .items
            .iter()
            .any(|item| matches!(item, LiveItem::Thinking(text) if text == "先看目录")));
    }

    /// 工具开始与结束按 id 配对；结束只改状态，不新增条目。
    #[test]
    fn tool_done_pairs_by_id() {
        let mut activity = LiveActivity::default();
        activity.apply(&tool_start("c1", "read_file"));
        activity.apply(&tool_start("c2", "search"));
        activity.apply(&Activity::ToolDone {
            id: "c1".into(),
            ok: true,
        });
        let tools: Vec<&ToolRun> = activity
            .items
            .iter()
            .filter_map(|item| match item {
                LiveItem::Tool(tool) => Some(tool),
                LiveItem::Thinking(_) => None,
            })
            .collect();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].ok, Some(true));
        assert_eq!(tools[1].ok, None);
        assert!(!activity.is_empty());
    }

    /// 工具超上限只丢最旧的，思考段不占名额。
    #[test]
    fn tool_cap_drops_the_oldest_tool() {
        let mut activity = LiveActivity::default();
        for i in 0..=TOOL_CAP {
            activity.apply(&tool_start(&format!("c{i}"), "read_file"));
        }
        assert_eq!(activity.tool_count(), TOOL_CAP);
        let first = activity
            .items
            .iter()
            .find_map(|item| match item {
                LiveItem::Tool(tool) => Some(tool.id.as_str()),
                LiveItem::Thinking(_) => None,
            })
            .unwrap();
        assert_eq!(first, "c1", "最旧的 c0 被丢掉");
    }
}
