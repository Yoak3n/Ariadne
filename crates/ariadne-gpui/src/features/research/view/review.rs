//! 复核页：课程摘要 + 批量补齐入口 + 聊天式连续修改。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _};

use super::shimmer::shimmer;
use super::ResearchView;
use crate::theme;

impl ResearchView {
    /// 修改方案预览：改动计数 + 干跑结论 + 应用/取消。
    fn completion_card(
        &self,
        plan: ariadne_pipeline::research::RevisionPlanResult,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let proposal = &plan.proposal;
        let dry = &plan.dry_run;
        let mut lines = vec![format!(
            "加 {} / 移 {} / 改名 {} / 撤下 {} / 加边 {} / 规格 {}",
            proposal.add_nodes.len(),
            proposal.move_nodes.len(),
            proposal.rename_nodes.len(),
            proposal.retire_nodes.len(),
            proposal.add_edges.len(),
            proposal.specs.len()
        )];
        if proposal.add_nodes.is_empty()
            && proposal.move_nodes.is_empty()
            && proposal.rename_nodes.is_empty()
            && proposal.retire_nodes.is_empty()
            && proposal.add_edges.is_empty()
            && proposal.specs.is_empty()
        {
            lines.push(if proposal.notes.trim().is_empty() {
                "方案里没有改动".to_string()
            } else {
                proposal.notes.clone()
            });
        } else if !proposal.notes.trim().is_empty() {
            lines.push(proposal.notes.clone());
        }
        for violation in &dry.violations {
            lines.push(format!("阻塞：{violation}"));
        }
        for warning in dry.warnings.iter().take(4) {
            lines.push(format!("提示：{warning}"));
        }
        v_flex()
            .id("workspace-completion-card")
            .gap_2()
            .p_3()
            .rounded(px(theme::RADIUS_MD))
            .bg(pal.bg_raised)
            .border_1()
            .border_color(if dry.ok { pal.accent } else { pal.error })
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(if dry.ok { pal.accent } else { pal.error })
                    .child(if dry.ok {
                        "修改方案（干跑通过，尚未写库）"
                    } else {
                        "修改方案被拦（不能应用）"
                    }),
            )
            .children(lines.into_iter().map(|line| {
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg_dim)
                    .child(line)
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("workspace-completion-apply")
                            .label("应用改动")
                            .disabled(!dry.ok)
                            .on_click(cx.listener(|this, _, _, cx| this.apply_completion(cx))),
                    )
                    .child(
                        Button::new("workspace-completion-cancel")
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_completion(cx))),
                    ),
            )
            .into_any_element()
    }

    /// 复核页：课程摘要 + 继续补齐 / 补规格 + 聊天式连续修改。
    pub fn render_review(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let nodes = self.snapshot.as_ref().map(|s| s.nodes.len()).unwrap_or(0);
        let specs = self.specs.len();
        let missing = self
            .snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot
                    .nodes
                    .iter()
                    .filter(|node| !self.specs.iter().any(|spec| spec.node_id == node.id))
                    .count()
            })
            .unwrap_or(0);
        let finished = self.finished.clone();
        let fill_running = self.fill_running;
        let can_fill = missing > 0 && !fill_running;
        let header = v_flex()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .pt_4()
            .pb_2()
            .child(
                h_flex()
                    .gap_3()
                    .items_baseline()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_LG))
                            .text_color(pal.fg)
                            .child("这门课的框架已经在库里"),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.fg_dim)
                            .child(format!(
                                "{nodes} 个节点 · {specs} 条分章规格 · {missing} 个缺规格"
                            )),
                    ),
            )
            .when_some(finished, |this, finished| {
                let (text, color) = match finished {
                    Ok(text) => (text, pal.ok),
                    Err(text) => (text, pal.error),
                };
                this.child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(color)
                        .child(text),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("workspace-continue")
                            .label("继续补齐")
                            .on_click(cx.listener(|this, _, _, cx| this.begin_generate(cx))),
                    )
                    .when(fill_running, |this| {
                        this.child(
                            shimmer(
                                "workspace-fill-shimmer",
                                "补规格中…",
                                theme::fs(theme::FS_XS),
                                pal.accent,
                            )
                            .flex_shrink_0(),
                        )
                    })
                    .when(!fill_running, |this| {
                        this.child(
                            Button::new("workspace-fill-specs")
                                .label("补规格")
                                .disabled(!can_fill)
                                .on_click(cx.listener(|this, _, _, cx| this.start_fill_specs(cx))),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child("在下面直接说想怎么改：agent 会先出改动方案，确认后再写库。"),
            );
        let header = if let Some(plan) = self.completion.clone() {
            header.child(self.completion_card(plan, cx))
        } else {
            header
        };
        v_flex()
            .size_full()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_conversation(window, cx)),
            )
            .into_any_element()
    }
}
