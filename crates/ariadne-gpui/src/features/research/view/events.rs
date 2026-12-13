//! 工作台事件归约：阶段点、进展日志、提问卡、澄清/生成/补规格/补齐收尾。
//!
//! 从 `view/actions.rs` 拆出（文件硬限）：这里只消费 mpsc 事件并改视图状态。

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use gpui::Context;

use super::questions::{question_summary, AskFormCard};
use super::ResearchView;
use crate::features::research::actions::ResearchEvent;
use crate::features::research::draft::DraftTree;
use crate::features::research::state::{ChatEntry, IntakeMode, Phase, StageStatus};

impl ResearchView {
    pub fn start_poll(&mut self, rx: Receiver<ResearchEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            match rx.try_recv() {
                Ok(event) => {
                    let mut done = false;
                    let _ = this.update(cx, |this, cx| {
                        this.handle_event(event, &mut done, cx);
                        cx.notify();
                    });
                    if done {
                        break;
                    }
                }
                Err(TryRecvError::Empty) => {
                    cx.background_executor()
                        .timer(Duration::from_millis(30))
                        .await;
                }
                Err(TryRecvError::Disconnected) => {
                    let _ = this.update(cx, |this, cx| {
                        this.running = false;
                        this.grill_running = false;
                        this.fill_running = false;
                        this.cancel = None;
                        this.pending = None;
                        this.notes
                            .push("任务连接已断开（进程可能已退出）".to_string());
                        if this.phase == Phase::Running {
                            this.progress_open = true;
                        }
                        cx.notify();
                    });
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_event(&mut self, event: ResearchEvent, done: &mut bool, cx: &mut Context<Self>) {
        match event {
            ResearchEvent::StageStart(id) => {
                self.mark(&id, StageStatus::Running);
            }
            ResearchEvent::StageEnd(id) => {
                self.mark(&id, StageStatus::Done);
            }
            ResearchEvent::Note(message) => {
                self.notes.push(message);
                if self.notes.len() > 300 {
                    self.notes.remove(0);
                }
            }
            ResearchEvent::Question(form) => {
                if self.grill_running || self.phase == Phase::Grill {
                    if let Some(domain) = self.domain_key(cx) {
                        let db_path = crate::store::state_db_path();
                        let text = question_summary(&form);
                        cx.background_executor()
                            .spawn(async move {
                                crate::store::append_grill_question(&db_path, &domain, &text).ok()
                            })
                            .detach();
                    }
                }
                let title = form
                    .title
                    .clone()
                    .unwrap_or_else(|| format!("{} 个问题", form.questions.len()));
                self.chat
                    .push(ChatEntry::system(format!("需要你确认：{title}")));
                self.question = Some(AskFormCard::from_form(form));
            }
            ResearchEvent::GrillDone(result) => {
                if let Some(pending) = self.pending.take() {
                    pending.cancel_all();
                }
                self.question = None;
                self.grill_running = false;
                self.cancel = None;
                match result {
                    Ok(reply) => {
                        let reply = *reply;
                        if !reply.reply.trim().is_empty() {
                            self.chat.push(ChatEntry::assistant(reply.reply));
                        }
                        if let Some(brief) = reply.brief {
                            let markdown = brief.to_markdown();
                            self.chat.push(ChatEntry::system(markdown.clone()));
                            self.brief_md = Some(markdown);
                            self.brief = Some(brief);
                        }
                        if let Some(draft) = reply.draft {
                            self.draft = Some(DraftTree::from_framework(&draft));
                            self.draft_editable = true;
                            self.mode = IntakeMode::Framework;
                            self.canvas_fitted = false;
                        }
                        if let Some(title) = reply.title {
                            if let Some(draft) = self.draft.as_mut() {
                                draft.title = title;
                            }
                        }
                        for rejection in reply.rejected {
                            self.chat
                                .push(ChatEntry::system(format!("提交被拦：{rejection}")));
                        }
                    }
                    Err(error) => {
                        self.chat
                            .push(ChatEntry::system(format!("澄清失败：{error}")));
                        self.finished = Some(Err(error));
                    }
                }
                *done = true;
            }
            ResearchEvent::CompletionPlan(result) => {
                if let Some(pending) = self.pending.take() {
                    pending.cancel_all();
                }
                self.question = None;
                self.completion_running = false;
                self.cancel = None;
                match result {
                    Ok(plan) => {
                        let proposal = &plan.proposal;
                        let mut text = format!(
                            "已出修改方案：加 {} / 移 {} / 改名 {} / 撤下 {} / 加边 {} / 规格 {}",
                            proposal.add_nodes.len(),
                            proposal.move_nodes.len(),
                            proposal.rename_nodes.len(),
                            proposal.retire_nodes.len(),
                            proposal.add_edges.len(),
                            proposal.specs.len()
                        );
                        if !proposal.notes.trim().is_empty() {
                            text.push('\n');
                            text.push_str(proposal.notes.trim());
                        }
                        if plan.dry_run.ok {
                            text.push_str("\n（干跑通过，确认后点「应用改动」）");
                        } else {
                            text.push_str(&format!(
                                "\n（干跑被拦：{}）",
                                plan.dry_run.violations.join("；")
                            ));
                        }
                        self.chat.push(ChatEntry::assistant(text.clone()));
                        if let Some(current) = &self.current {
                            let db_path = crate::store::state_db_path();
                            let domain = current.name.clone();
                            cx.background_executor()
                                .spawn(async move {
                                    crate::store::append_grill_reply(&db_path, &domain, &text).ok();
                                })
                                .detach();
                        }
                        self.completion = Some(*plan);
                        self.finished = None;
                    }
                    Err(error) => {
                        self.chat
                            .push(ChatEntry::system(format!("修改方案失败：{error}")));
                        self.finished = Some(Err(format!("修改方案失败：{error}")));
                    }
                }
                *done = true;
            }
            ResearchEvent::FillDone(result) => {
                self.fill_running = false;
                self.cancel = None;
                match result {
                    Ok(report) => {
                        self.finished = Some(Ok(format!(
                            "补规格完成：落库 {} 条，仍缺 {} 个节点",
                            report.accepted,
                            report.missing_node_ids.len()
                        )));
                        for rejection in &report.rejections {
                            self.notes.push(format!("规格拒收：{rejection}"));
                        }
                        self.refresh_specs(cx);
                    }
                    Err(error) => {
                        self.finished = Some(Err(format!("补规格失败：{error}")));
                    }
                }
                *done = true;
            }
            ResearchEvent::Done(result) => {
                if let Some(pending) = self.pending.take() {
                    pending.cancel_all();
                }
                self.question = None;
                self.running = false;
                self.cancel = None;
                let ok = result.is_ok();
                if let Err(error) = &result {
                    self.notes.push(format!("生成中止：{error}"));
                }
                self.finished = Some(match &result {
                    Ok(()) => Ok("生成完成：框架与规格已落库。".to_string()),
                    Err(error) => Err(error.clone()),
                });
                if ok {
                    self.phase = Phase::Review;
                } else {
                    // 失败时把抽屉打开：用户第一眼就能看到最后停在哪个阶段、日志说了什么。
                    self.progress_open = true;
                }
                if let Some(domain) = self.started_domain.take() {
                    cx.emit(super::ResearchFinished { domain, ok });
                }
                *done = true;
            }
        }
    }

    fn mark(&mut self, stage_id: &str, status: StageStatus) {
        if let Some(index) = ariadne_pipeline::run::Stage::ALL
            .iter()
            .position(|stage| stage.id() == stage_id)
        {
            self.stages[index] = status;
        }
    }
}
