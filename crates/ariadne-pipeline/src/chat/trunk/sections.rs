//! 线② 的基础提示词段：主线和支线共用的那几段。
//!
//! 教学块说明（`blocks`）必须在支线也在场：支线同样会讲解，只是不注入主线教学
//! 模式（`learn`）与本节规格（`spec`）。

use cos::system_prompt::PromptSection;

use crate::prompts;

/// 主线教学的本轮要求（追加到 `state` 摘要末尾才生效，见 `turn.rs`）。
pub(super) const LEARN_REMINDER: &str =
    "\n（本轮在主线学习：按 spec 段的「讲什么」把整节讲完；需要复述时邀请用户到分支。）";

/// 教学块提醒：主线和支线都追加；语法细节在 `blocks` 段。
pub(super) const BLOCK_REMINDER: &str = concat!(
    "\n（可用教学块只有 :::callout / :::quiz / :::chart，",
    "格式见上面的「教学块」说明；不用块也能讲清楚就别用。）"
);

/// 纪律 / 角色 / 教学块 / 本轮状态。
pub(super) fn base_sections(digest: String) -> Vec<PromptSection> {
    vec![
        prompts::section(prompts::CORE, prompts::ORDER_CORE),
        prompts::section(prompts::TRUNK, prompts::ORDER_ROLE),
        prompts::section(prompts::BLOCKS, prompts::ORDER_BLOCKS),
        PromptSection::new("state", prompts::ORDER_RUNTIME, digest),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 主线与支线共用这一组段：支线轮也拿到教学块语法。
    #[test]
    fn blocks_segment_is_in_the_shared_base() {
        let sections = base_sections("state".into());
        let names: Vec<&str> = sections
            .iter()
            .map(|section| section.name.as_str())
            .collect();
        assert_eq!(names, ["core", "trunk", "blocks", "state"]);
        let orders: Vec<i32> = sections.iter().map(|section| section.order).collect();
        assert_eq!(
            orders,
            [
                prompts::ORDER_CORE,
                prompts::ORDER_ROLE,
                prompts::ORDER_BLOCKS,
                prompts::ORDER_RUNTIME
            ]
        );
        assert!(prompts::validate_line(&sections).is_ok());
    }

    /// 状态摘要末尾的提醒只列三种块，并明确「不用也行」。
    #[test]
    fn block_reminder_names_the_three_blocks() {
        for marker in [":::callout", ":::quiz", ":::chart"] {
            assert!(BLOCK_REMINDER.contains(marker), "缺少 {marker}");
        }
        assert!(BLOCK_REMINDER.contains("不用块也能讲清楚就别用"));
        assert!(LEARN_REMINDER.contains("主线学习"));
    }
}
