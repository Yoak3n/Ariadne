//! 生成中的**实时状态**：一轮还没落库时的正文、过程活动与换节阶段。
//!
//! 这是等待期的显示，不是事实源：轮末清空，真卡片由会话投影接手
//! （与 web `useChatLine` 的 `streaming` / `activity` / `phase` 同性质）。
//! 画布占位卡与右栏实时面共用这一份——同一件事只有一个说法。
//!
//! 纯数据结构 + 纯函数（措辞 / 预览），不碰 gpui。
//! 过程活动的归并在 [`super::live_activity`]。

use ariadne_pipeline::run::{Activity, SectionPhase};

use super::live_activity::LiveActivity;
use crate::features::conversation::card_meta;

/// 一轮还没落库时的实时状态。
#[derive(Debug, Default, Clone)]
pub(crate) struct LiveTurn {
    /// 这一轮落在哪条支线（`None` = 主干）。
    pub branch: Option<String>,
    /// 支线的可读名（抬头用；主干为 `None`）。
    pub label: Option<String>,
    /// 你问的那句（主干学习轮 / 术语追问没有）。
    pub user: Option<String>,
    /// 换节阶段（收束到第几层 / 开始生成）。
    pub phase: Option<SectionPhase>,
    /// 正在到达的正文。
    pub reply: String,
    /// 正在发生什么（思考与工具往返，按到达顺序）。
    pub activity: LiveActivity,
}

impl LiveTurn {
    /// 开一轮：落在哪条支线、抬头名、你问的那句（没有就 `None`）。
    pub(crate) fn start(
        &mut self,
        branch: Option<String>,
        label: Option<String>,
        user: Option<String>,
    ) {
        *self = Self {
            branch,
            label,
            user,
            phase: None,
            reply: String::new(),
            activity: LiveActivity::default(),
        };
    }

    /// 正文增量。
    pub(crate) fn push_delta(&mut self, text: &str) {
        self.reply.push_str(text);
    }

    /// 一条过程活动（思考追加 / 工具按 id 配对）。
    pub(crate) fn push_activity(&mut self, activity: &Activity) {
        self.activity.apply(activity);
    }

    /// 换节阶段。
    pub(crate) fn set_phase(&mut self, phase: SectionPhase) {
        self.phase = Some(phase);
    }

    /// 状态行（画布占位卡与右栏抬头共用）。
    ///
    /// 换节时带阶段与收束目标；普通对话轮说清「在哪儿生成」。
    pub(crate) fn headline(&self) -> String {
        if let Some(phase) = &self.phase {
            let what = card_meta::phase_target(phase)
                .or_else(|| self.label.clone())
                .unwrap_or_else(|| "主干".into());
            return format!("{} · {what}", card_meta::phase_text(Some(phase)));
        }
        match (&self.label, &self.branch) {
            (Some(label), _) => format!("生成中 · 支线「{label}」"),
            (None, Some(_)) => "生成中 · 支线".into(),
            // 主干上的生成轮就是换节：还是「准备本节」阶段，没说「生成」。
            (None, None) => "正在准备本节".into(),
        }
    }

    /// 还没有正文与活动时的一句话（不是空白，是在准备）。
    pub(crate) fn waiting_text(&self) -> &'static str {
        if self.branch.is_some() {
            "正在准备回答…"
        } else {
            "正在准备本节…"
        }
    }

    /// 正文尾部一段（占位卡放不下全文，给最新到达的那段）。
    pub(crate) fn reply_preview(&self) -> Option<String> {
        live_preview(&self.reply, 120)
    }

    /// 这段等待期有没有东西可看（正文或过程活动）。
    pub(crate) fn has_content(&self) -> bool {
        !self.reply.trim().is_empty() || !self.activity.is_empty()
    }
}

/// 正文尾部预览：压平空白、只留最后 `limit` 个字符（超了加省略号）。
pub(crate) fn live_preview(text: &str, limit: usize) -> Option<String> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return None;
    }
    let count = flat.chars().count();
    if count <= limit {
        return Some(flat);
    }
    let tail: String = flat.chars().skip(count - limit).collect();
    Some(format!("…{tail}"))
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

    /// 状态行：换节带阶段与目标；普通轮说清落在哪儿。
    #[test]
    fn headline_speaks_phase_or_branch() {
        let mut live = LiveTurn::default();
        assert_eq!(live.headline(), "正在准备本节");

        live.start(Some("br_1".into()), Some("装饰器".into()), None);
        assert_eq!(live.headline(), "生成中 · 支线「装饰器」");

        live.set_phase(SectionPhase::Generate);
        assert_eq!(live.headline(), "正在生成 · 装饰器");

        live.set_phase(SectionPhase::Converge {
            level: 2,
            total: 3,
            label: "装饰器".into(),
            trunk: false,
        });
        assert_eq!(live.headline(), "收束摘要 · 第 2/3 层 · 支线「装饰器」");
    }

    /// 空背景：主干说「本节」，支线说「回答」。
    #[test]
    fn waiting_text_names_the_target() {
        assert_eq!(LiveTurn::default().waiting_text(), "正在准备本节…");
        let mut branch = LiveTurn::default();
        branch.start(Some("br_1".into()), None, None);
        assert_eq!(branch.waiting_text(), "正在准备回答…");
    }

    /// 预览取尾部、压平空白；空正文没有预览。
    #[test]
    fn preview_keeps_the_latest_part() {
        assert_eq!(live_preview("  \n ", 120), None);
        assert_eq!(live_preview("一  二\n三", 120).as_deref(), Some("一 二 三"));
        let long = "甲".repeat(10) + &"乙".repeat(10);
        let preview = live_preview(&long, 5).unwrap();
        assert_eq!(preview, "…乙乙乙乙乙");
    }

    /// 有活动就算有内容（正文还没到时右栏也不摆占位句）。
    #[test]
    fn activity_counts_as_content() {
        let mut live = LiveTurn::default();
        assert!(!live.has_content());
        live.push_activity(&tool_start("c1", "list_dir"));
        assert!(live.has_content());
    }
}
