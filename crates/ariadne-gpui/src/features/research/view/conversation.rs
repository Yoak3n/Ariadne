//! 右栏：澄清对话 / 提问卡 / 输入区 / 复核摘要。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _};

use super::ResearchView;
use crate::features::research::state::{ChatRole, Phase};
use crate::theme;

impl ResearchView {
    pub(super) fn render_conversation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let entries = self.chat.iter().enumerate().map(|(index, entry)| {
            let (label, color) = match entry.role {
                ChatRole::User => ("你", pal.accent),
                ChatRole::Assistant => ("agent", pal.ok),
                ChatRole::System => ("进展", pal.fg_faint),
            };
            v_flex()
                .id(gpui::ElementId::Name(format!("chat-{index}").into()))
                .gap_1()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(color)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(if entry.role == ChatRole::System {
                            pal.fg_dim
                        } else {
                            pal.fg
                        })
                        .line_height(gpui::relative(theme::LH_BASE))
                        .child(if entry.role == ChatRole::Assistant {
                            TextView::markdown(format!("chat-md-{index}"), entry.text.clone())
                                .into_any_element()
                        } else {
                            div().child(entry.text.clone()).into_any_element()
                        }),
                )
        });

        let transcript = div()
            .id("workspace-chat-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .px_4()
            .py_3()
            .child(v_flex().gap_3().children(entries));

        let mut footer = v_flex().gap_2().px_4().pb_4().pt_2();
        if self.question.is_some() {
            // 表单自己带提交/跳过；页脚聊天输入先收起来，避免「打字被当成答案」。
            footer = footer.child(self.render_question_form(window, cx));
        } else {
            let can_send = !self.running && !self.grill_running;
            footer = footer
                .child(Textarea::new(&self.chat_input).min_h(px(38.0)))
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Button::new("workspace-send")
                                .label("发送")
                                .disabled(!can_send)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.send_grill(window, cx)),
                                ),
                        )
                        .when(self.grill_running, |this| {
                            this.child(
                                div()
                                    .text_size(theme::fs(theme::FS_XS))
                                    .text_color(pal.accent)
                                    .child("澄清中…"),
                            )
                        })
                        .child(div().flex_1())
                        .when(
                            self.phase == Phase::Grill && !self.grill_running && !self.running,
                            |this| {
                                this.child(
                                    Button::new("workspace-start-generate")
                                        .label("开始生成")
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.begin_generate(cx)),
                                        ),
                                )
                            },
                        ),
                );
        }

        v_flex()
            .size_full()
            .child(transcript)
            .child(footer)
            .into_any_element()
    }

    /// 补齐方案预览：改动计数 + 干跑结论 + 应用/取消。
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
                        "补齐方案（干跑通过，尚未写库）"
                    } else {
                        "补齐方案被拦（不能应用）"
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

    /// 复核页：已有框架/规格 + 继续补齐 / 新建。
    pub(super) fn render_review(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let completion = self.completion.clone();
        let completion_running = self.completion_running;
        let can_fill = missing > 0 && !fill_running;
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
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
                    .child(
                        Button::new("workspace-fill-specs")
                            .label(if fill_running {
                                "补规格中…"
                            } else {
                                "补规格"
                            })
                            .disabled(!can_fill)
                            .on_click(cx.listener(|this, _, _, cx| this.start_fill_specs(cx))),
                    )
                    .child(
                        Button::new("workspace-completion")
                            .label(if completion_running {
                                "补齐方案生成中…"
                            } else {
                                "让 agent 补齐"
                            })
                            .disabled(completion.is_some() || completion_running)
                            .on_click(cx.listener(|this, _, _, cx| this.start_completion(cx))),
                    ),
            )
            .when_some(completion, |this, plan| {
                this.child(self.completion_card(plan, cx))
            })
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child("「继续补齐」会从已有框架继续搜集资料并补规格；左侧画布可查看结构。"),
            )
            .into_any_element()
    }
}
