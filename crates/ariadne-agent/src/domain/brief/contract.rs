//! 学习需求澄清的契约与工具层门槛（纯逻辑，可单测）。
//!
//! 澄清阶段把「用户想学什么」收敛成一份 brief：目标、范围、起点、深浅、用途、
//! 必须包含/明确不学、材料说明、验收。工具层只校验形状与长度；brief 不落业务表，
//! 由编排层写工作区文件并注入后续阶段的任务消息。

use serde::{Deserialize, Serialize};

/// 目标最长字数。
pub const MAX_GOAL_CHARS: usize = 200;
/// 单条条目最长字数。
pub const MAX_ITEM_CHARS: usize = 200;
/// 列表类字段最多条数。
pub const MAX_ITEMS: usize = 12;

/// 澄清后的学习需求。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningBrief {
    /// 一句话目标（必填）。
    pub goal: String,
    /// 本次要覆盖的范围。
    #[serde(default)]
    pub scope_in: Vec<String>,
    /// 明确不学的范围。
    #[serde(default)]
    pub scope_out: Vec<String>,
    /// 起点（零基础 / 有某语言基础 / 有某领域经验）。
    #[serde(default)]
    pub starting_point: String,
    /// 深浅（够用 / 体系 / 深入原理）。
    #[serde(default)]
    pub depth: String,
    /// 用途与偏向（工程上手 / 体系理解 / 应急速成 / 兴趣）。
    #[serde(default)]
    pub usage: String,
    /// 必须包含的主题。
    #[serde(default)]
    pub must_have: Vec<String>,
    /// 材料说明（用户已有资料 / 希望优先用哪类资料）。
    #[serde(default)]
    pub materials_note: String,
    /// 怎么算学会（验收）。
    #[serde(default)]
    pub acceptance: Vec<String>,
}

impl LearningBrief {
    /// 给人看的 Markdown（写 `brief.md`、注入任务消息）。
    pub fn to_markdown(&self) -> String {
        let mut out = String::from("# 学习需求澄清\n");
        out.push_str(&format!("- 目标：{}\n", self.goal.trim()));
        push_line(&mut out, "起点", &self.starting_point);
        push_line(&mut out, "深浅", &self.depth);
        push_line(&mut out, "用途", &self.usage);
        push_list(&mut out, "要覆盖", &self.scope_in);
        push_list(&mut out, "明确不学", &self.scope_out);
        push_list(&mut out, "必须包含", &self.must_have);
        push_line(&mut out, "材料说明", &self.materials_note);
        push_list(&mut out, "验收", &self.acceptance);
        out
    }
}

fn push_line(out: &mut String, label: &str, value: &str) {
    let value = value.trim();
    if !value.is_empty() {
        out.push_str(&format!("- {label}：{value}\n"));
    }
}

fn push_list(out: &mut String, label: &str, items: &[String]) {
    let items: Vec<&str> = items
        .iter()
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .collect();
    if !items.is_empty() {
        out.push_str(&format!("- {label}：{}\n", items.join("；")));
    }
}

/// 工具层门槛：goal 必填；列表裁剪空项并限长；超限整份拒收。
pub fn validate_brief(mut brief: LearningBrief) -> Result<LearningBrief, String> {
    brief.goal = brief.goal.trim().to_string();
    if brief.goal.is_empty() {
        return Err("brief 的 goal 不能为空（一句话目标）".to_string());
    }
    if brief.goal.chars().count() > MAX_GOAL_CHARS {
        return Err(format!("goal 太长（最多 {MAX_GOAL_CHARS} 字）"));
    }
    for (label, value) in [
        ("starting_point", &mut brief.starting_point),
        ("depth", &mut brief.depth),
        ("usage", &mut brief.usage),
        ("materials_note", &mut brief.materials_note),
    ] {
        let trimmed = value.trim().to_string();
        if trimmed.chars().count() > MAX_ITEM_CHARS {
            return Err(format!("{label} 太长（最多 {MAX_ITEM_CHARS} 字）"));
        }
        *value = trimmed;
    }
    for (label, items) in [
        ("scope_in", &mut brief.scope_in),
        ("scope_out", &mut brief.scope_out),
        ("must_have", &mut brief.must_have),
        ("acceptance", &mut brief.acceptance),
    ] {
        *items = items
            .drain(..)
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect();
        if items.len() > MAX_ITEMS {
            return Err(format!("{label} 最多 {MAX_ITEMS} 条"));
        }
        if let Some(too_long) = items
            .iter()
            .find(|item| item.chars().count() > MAX_ITEM_CHARS)
        {
            return Err(format!(
                "{label} 里有一条太长（最多 {MAX_ITEM_CHARS} 字）：{too_long}"
            ));
        }
    }
    Ok(brief)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_is_required_and_trimmed() {
        let error = validate_brief(LearningBrief::default()).unwrap_err();
        assert!(error.contains("goal"));
        let brief = validate_brief(LearningBrief {
            goal: "  学会异步编程  ".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(brief.goal, "学会异步编程");
    }

    #[test]
    fn empty_items_are_dropped_and_lists_are_capped() {
        let brief = validate_brief(LearningBrief {
            goal: "目标".into(),
            scope_in: vec!["  ".into(), " 协程 ".into()],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(brief.scope_in, vec!["协程".to_string()]);

        let too_many = LearningBrief {
            goal: "目标".into(),
            scope_in: (0..MAX_ITEMS + 1).map(|i| format!("项{i}")).collect(),
            ..Default::default()
        };
        assert!(validate_brief(too_many).is_err());
    }

    #[test]
    fn markdown_skips_empty_blocks() {
        let brief = LearningBrief {
            goal: "学会异步编程".into(),
            usage: "工程上手".into(),
            ..Default::default()
        };
        let text = brief.to_markdown();
        assert!(text.contains("目标：学会异步编程"));
        assert!(text.contains("用途：工程上手"));
        assert!(!text.contains("材料说明"));
    }
}
