//! 工作台动作：澄清 / 生成 / 画布编辑 / 提问卡回答。
//!
//! 只是把视图状态映射到管线入口；长耗时（seed / 生成 / 澄清）都不在 UI 线程跑。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gpui::{Context, Window};

use super::ResearchView;
use crate::features::research::actions::{self, PendingQuestions};
use crate::features::research::state::{ChatEntry, Phase, StageStatus};
use crate::store;

impl ResearchView {
    /// 开局澄清（首轮）。
    pub fn start_grill(&mut self, cx: &mut Context<Self>) {
        if self.grill_running || self.running {
            return;
        }
        self.chat.push(ChatEntry::system(
            "开始澄清：agent 会先问几个最关键的问题。",
        ));
        self.start_grill_turn("开始澄清".to_string(), cx);
    }

    /// 聊天发送：澄清阶段走 grill，复核阶段走课程修订（同一个输入框）。
    pub fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Grill => self.send_grill(window, cx),
            Phase::Review => self.send_revision(window, cx),
            _ => {}
        }
    }

    /// 发一条澄清消息（没有提问卡时走新一轮；有卡时按回答处理）。
    pub fn send_grill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.chat_input.read(cx).value().trim().to_string();
        if message.is_empty() {
            return;
        }
        if self.question.is_some() {
            return;
        }
        if self.grill_running || self.running {
            return;
        }
        // 清空但保留同一个输入实体：Enter 的订阅与焦点都不丢。
        self.chat_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.start_grill_turn(message, cx);
    }

    fn start_grill_turn(&mut self, message: String, cx: &mut Context<Self>) {
        let Some(domain) = self.domain_key(cx) else {
            self.error = Some("先写一句学习目标，或搭一个框架".to_string());
            cx.notify();
            return;
        };
        if message != "开始澄清" {
            self.chat.push(ChatEntry::user(message.clone()));
        }
        let brief = self.brief_md.clone();
        let framework = self
            .draft
            .as_ref()
            .map(|draft| draft.to_outline_text())
            .filter(|text| !text.trim().is_empty());
        let (tx, rx) = std::sync::mpsc::channel();
        let ask = PendingQuestions::new(tx.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending = Some(ask.clone());
        self.cancel = Some(cancel.clone());
        self.grill_running = true;
        self.phase = Phase::Grill;
        self.finished = None;
        self.error = None;
        actions::run_grill(domain, message, brief, framework, cancel, ask, tx);
        self.start_poll(rx, cx);
        cx.notify();
    }

    /// 开始生成：有可编辑草稿先种子落库，再跑六阶段（Build 因已有节点自动跳过）。
    pub fn begin_generate(&mut self, cx: &mut Context<Self>) {
        if self.running || self.grill_running {
            return;
        }
        if self.draft.is_some() && self.draft_editable {
            let Some(draft) = self.draft.as_ref() else {
                return;
            };
            let framework = match draft.to_framework() {
                Ok(framework) => framework,
                Err(error) => {
                    self.draft_error = Some(error);
                    cx.notify();
                    return;
                }
            };
            let domain = self
                .domain_key(cx)
                .unwrap_or_else(|| framework.title.clone());
            let title = framework.title.clone();
            let db_path = store::state_db_path();
            let domain_for_task = domain.clone();
            let task = cx.background_executor().spawn(async move {
                store::seed_framework(&db_path, &domain_for_task, &title, &framework)
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |this, cx| match result {
                    Ok(report) => {
                        this.draft_editable = false;
                        this.error = None;
                        cx.emit(crate::features::research::GraphChanged);
                        this.start_generate_with(domain, Some(report.domain_id), true, false, cx);
                    }
                    Err(error) => {
                        this.draft_error = Some(format!("框架落库失败：{error}"));
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        if let Some(current) = self.current.clone() {
            if self.snapshot.as_ref().is_some_and(|s| !s.nodes.is_empty()) {
                self.start_generate_with(current.name, Some(current.id), true, true, cx);
                return;
            }
        }
        let Some(domain) = self.domain_key(cx) else {
            self.error = Some("先写一句学习目标，或搭一个框架".to_string());
            cx.notify();
            return;
        };
        self.start_generate_with(domain, None, false, false, cx);
    }

    fn start_generate_with(
        &mut self,
        domain: String,
        domain_id: Option<String>,
        resume: bool,
        regrow: bool,
        cx: &mut Context<Self>,
    ) {
        if self.running {
            return;
        }
        let brief = self
            .brief_md
            .clone()
            .or_else(|| self.brief.as_ref().map(|brief| brief.to_markdown()));
        let references = self.refs.items.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ask = PendingQuestions::new(tx.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending = Some(ask.clone());
        self.cancel = Some(cancel.clone());
        self.running = true;
        self.grill_running = false;
        self.progress_open = false;
        self.phase = Phase::Running;
        self.started_domain = Some(domain.clone());
        self.stages = [StageStatus::Pending; ariadne_pipeline::run::Stage::ALL.len()];
        self.notes.clear();
        self.finished = None;
        self.error = None;
        self.question = None;
        self.chat.push(ChatEntry::system(if resume {
            "继续补齐：从已有框架继续，跳过搭图。"
        } else {
            "开始生成：先计划、再搜集资料、最后补规格。"
        }));
        actions::run_generate(
            actions::GenerateRequest {
                domain,
                domain_id,
                brief,
                resume,
                regrow,
                references,
            },
            cancel,
            ask,
            tx,
        );
        self.start_poll(rx, cx);
        cx.notify();
    }

    /// 复核阶段的连续对话：把用户要求交给修订 agent，先出一份改动方案。
    pub fn send_revision(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let requirement = self.chat_input.read(cx).value().trim().to_string();
        if requirement.is_empty()
            || self.question.is_some()
            || self.busy()
            || self.completion.is_some()
        {
            return;
        }
        let Some(current) = self.current.clone() else {
            self.error = Some("先选一门课".to_string());
            cx.notify();
            return;
        };
        self.chat_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.chat.push(ChatEntry::user(requirement.clone()));
        let (tx, rx) = std::sync::mpsc::channel();
        let ask = PendingQuestions::new(tx.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending = Some(ask.clone());
        self.cancel = Some(cancel.clone());
        self.completion = None;
        self.completion_running = true;
        self.finished = None;
        self.error = None;
        actions::run_completion_plan(current.id, current.name, requirement, cancel, ask, tx);
        self.start_poll(rx, cx);
        cx.notify();
    }

    /// 取消待应用的修改方案。
    pub fn cancel_completion(&mut self, cx: &mut Context<Self>) {
        self.completion = None;
        cx.notify();
    }

    /// 应用修改方案（写前备份 + 事务）。
    pub fn apply_completion(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.completion.take() else {
            return;
        };
        let Some(current) = self.current.clone() else {
            return;
        };
        let db_path = store::state_db_path();
        let backup_dir = store::app_data_dir().join("backups");
        let domain_id = current.id.clone();
        let domain_name = current.name.clone();
        let submission = plan.proposal.clone();
        self.completion_running = true;
        let apply_path = db_path.clone();
        let apply_backup = backup_dir.clone();
        let task = cx.background_executor().spawn(async move {
            let result = store::apply_revision(&apply_path, &domain_id, &submission, &apply_backup);
            if let Ok(applied) = &result {
                let text = format!(
                    "已应用修改方案：加 {} / 移 {} / 改名 {} / 撤下 {} / 加边 {} / 规格 {}",
                    applied.added,
                    applied.moved,
                    applied.renamed,
                    applied.retired,
                    applied.edges,
                    applied.specs
                );
                store::append_grill_reply(&apply_path, &domain_name, &text).ok();
            }
            result
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.completion_running = false;
                match result {
                    Ok(applied) => {
                        this.finished = Some(Ok(format!(
                            "已应用修改方案：加 {} / 移 {} / 改名 {} / 撤下 {} / 加边 {} / 规格 {}",
                            applied.added,
                            applied.moved,
                            applied.renamed,
                            applied.retired,
                            applied.edges,
                            applied.specs
                        )));
                        this.load_workspace(current, cx);
                        cx.emit(crate::features::research::GraphChanged);
                    }
                    Err(error) => {
                        this.finished = Some(Err(format!("应用修改方案失败：{error}")));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// 只补缺规格的节点（不重跑全图）。
    pub fn start_fill_specs(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let Some(current) = self.current.clone() else {
            self.error = Some("先选一门课".to_string());
            cx.notify();
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.fill_running = true;
        self.finished = None;
        self.notes.clear();
        self.notes
            .push("补规格：只给缺规格的节点跑一轮…".to_string());
        actions::run_fill_specs(current.id, current.name, self.brief_md.clone(), cancel, tx);
        self.start_poll(rx, cx);
        cx.notify();
    }

    /// 停止在跑的生成/澄清。
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.cancel {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(pending) = &self.pending {
            pending.cancel_all();
        }
        self.question = None;
        self.notes
            .push("已请求停止：在途工具会被协作打断…".to_string());
        cx.notify();
    }
}
