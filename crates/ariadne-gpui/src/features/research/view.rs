//! 线① 视图：起跑 / 续跑 / 停止 + 六阶段清单 + 事件日志。
//! 编排口径与桌面端命令层一致；这里只做适配，不写管线分支。
//!
//! 参考资料输入在 `references`，这一帧的界面在 `render`。

mod references;
mod render;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use ariadne_pipeline::db::DomainRow;
use ariadne_pipeline::run::Stage;
use gpui::prelude::*;
use gpui::{div, px, AppContext, ClickEvent, Context, Entity, EventEmitter, ScrollHandle, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, ActiveTheme as _};

use crate::features::research::actions::{self, ResearchEvent};
use crate::{store, theme};

#[derive(Clone, Copy, PartialEq)]
enum StageStatus {
    Pending,
    Running,
    Done,
}

/// 一次生成收尾：壳据此刷新课程列表（成功时切到新课程）。
pub(crate) struct ResearchFinished {
    /// 本次发起时填的学习需求（= 课程稳定键）。
    pub domain: String,
    pub ok: bool,
}

pub(crate) struct ResearchView {
    input: Entity<InputState>,
    /// 当前选中的课程（续跑留空时用它，而不是「最新那门」）。
    current: Option<DomainRow>,
    /// 续跑模式（留空发送 = 用当前课程）。
    resume: bool,
    running: bool,
    /// 本次发起的需求（收尾事件带出去）。
    started_domain: Option<String>,
    stages: [StageStatus; Stage::ALL.len()],
    log: Vec<String>,
    /// 进展日志的滚动位置（滚动条常显，长日志可拖）。
    log_scroll: ScrollHandle,
    finished: Option<Result<String, String>>,
    cancel: Option<Arc<AtomicBool>>,
    /// 参考资料选择（本地文件 / 网址 / 粘贴长文本）。
    refs: references::ReferenceDrafts,
}

impl EventEmitter<ResearchFinished> for ResearchView {}

impl ResearchView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("学习需求（留空 + 续跑 = 当前课程）")
        });
        Self {
            input,
            current: None,
            resume: false,
            running: false,
            started_domain: None,
            stages: [StageStatus::Pending; Stage::ALL.len()],
            log: Vec::new(),
            log_scroll: ScrollHandle::default(),
            finished: None,
            cancel: None,
            refs: references::ReferenceDrafts::new(window, cx),
        }
    }

    /// 壳切课：只影响「续跑留空」的默认目标；不打断已在跑的生成。
    pub(crate) fn set_current(&mut self, domain: Option<DomainRow>) {
        self.current = domain;
    }

    /// 有一次生成在跑（删课程前由壳询问）。
    pub(crate) fn busy(&self) -> bool {
        self.running
    }

    fn toggle_resume(&mut self, cx: &mut Context<Self>) {
        self.resume = !self.resume;
        cx.notify();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let mut domain = self.input.read(cx).value().trim().to_string();
        if domain.is_empty() && self.resume {
            // 续跑：用当前选中的课程；没有选中才回落最近领域。
            match self.current.as_ref().map(|d| d.name.clone()) {
                Some(selected) => domain = selected,
                None => match store::latest_domain(&store::state_db_path()) {
                    Ok(d) => domain = d.name,
                    Err(e) => {
                        self.finished = Some(Err(e));
                        cx.notify();
                        return;
                    }
                },
            }
        }
        if domain.is_empty() {
            self.finished = Some(Err(
                "先写一句学习需求（如：我想在两周内上手 Python 异步编程）".into(),
            ));
            cx.notify();
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.started_domain = Some(domain.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let references = self.refs.items.clone();
        actions::run_generate(domain, self.resume, references, cancel, tx);
        self.running = true;
        self.stages = [StageStatus::Pending; Stage::ALL.len()];
        self.log.clear();
        self.finished = None;
        self.start_poll(rx, cx);
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.cancel {
            flag.store(true, Ordering::SeqCst);
            self.log.push("已请求停止：在途工具会被协作打断…".into());
            cx.notify();
        }
    }

    fn start_poll(&mut self, rx: Receiver<ResearchEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            match rx.try_recv() {
                Ok(ev) => {
                    let mut done: Option<Result<(), String>> = None;
                    let _ = this.update(cx, |this, cx| match ev {
                        ResearchEvent::StageStart(id) => {
                            this.mark(&id, StageStatus::Running);
                            cx.notify();
                        }
                        ResearchEvent::StageEnd(id) => {
                            this.mark(&id, StageStatus::Done);
                            cx.notify();
                        }
                        ResearchEvent::Note(msg) => {
                            this.log.push(msg);
                            if this.log.len() > 200 {
                                this.log.remove(0);
                            }
                            cx.notify();
                        }
                        ResearchEvent::Done(result) => {
                            this.running = false;
                            this.cancel = None;
                            this.finished = Some(match &result {
                                Ok(()) => Ok("生成完成：图谱与规格已落库，去「资料」看".into()),
                                Err(e) => Err(e.clone()),
                            });
                            let ok = result.is_ok();
                            if let Some(domain) = this.started_domain.take() {
                                cx.emit(ResearchFinished { domain, ok });
                            }
                            done = Some(result);
                            cx.notify();
                        }
                    });
                    if done.is_some() {
                        break;
                    }
                }
                Err(TryRecvError::Empty) => {
                    cx.background_executor()
                        .timer(Duration::from_millis(30))
                        .await;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        })
        .detach();
    }

    fn mark(&mut self, stage_id: &str, status: StageStatus) {
        if let Some(idx) = Stage::ALL.iter().position(|s| s.id() == stage_id) {
            self.stages[idx] = status;
        }
    }

    fn controls(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();
        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(Input::new(&self.input).flex_1().min_w(px(200.)))
            .child(
                div()
                    .id("resume-toggle")
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .text_size(theme::fs(theme::FS_XS))
                    .cursor_pointer()
                    .when(self.resume, |d| d.bg(pal.accent).text_color(pal.bg))
                    .when(!self.resume, |d| {
                        d.bg(pal.bg_soft)
                            .text_color(pal.fg_dim)
                            .border_1()
                            .border_color(t.border)
                    })
                    .child("续跑")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.toggle_resume(cx);
                    })),
            )
            .child(if self.running {
                Button::new("stop")
                    .label("停止")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.stop(cx);
                    }))
                    .into_any_element()
            } else {
                Button::new("start")
                    .label("起跑")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.start(cx);
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }
}
