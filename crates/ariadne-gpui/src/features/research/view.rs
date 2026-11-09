//! 线① 视图：起跑 / 续跑 / 停止 + 六阶段清单 + 事件日志。
//! 编排口径与桌面端命令层一致；这里只做适配，不写管线分支。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use ariadne_pipeline::run::Stage;
use gpui::prelude::*;
use gpui::{div, px, AppContext, ClickEvent, Context, Entity, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use crate::features::research::actions::{self, ResearchEvent};
use crate::{store, theme};

#[derive(Clone, Copy, PartialEq)]
enum StageStatus {
    Pending,
    Running,
    Done,
}

pub(crate) struct ResearchView {
    input: Entity<InputState>,
    /// 续跑模式（留空发送 = 用最近领域）。
    resume: bool,
    running: bool,
    stages: [StageStatus; Stage::ALL.len()],
    log: Vec<String>,
    finished: Option<Result<String, String>>,
    cancel: Option<Arc<AtomicBool>>,
    /// 用户主动传入的参考资料（文件；URL/文本粘贴随后补）。
    references: Vec<ariadne_pipeline::research::ReferenceInput>,
}

impl ResearchView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("学习需求（留空 + 续跑 = 最近领域）")
        });
        Self {
            input,
            resume: false,
            running: false,
            stages: [StageStatus::Pending; Stage::ALL.len()],
            log: Vec::new(),
            finished: None,
            cancel: None,
            references: Vec::new(),
        }
    }

    fn toggle_resume(&mut self, cx: &mut Context<Self>) {
        self.resume = !self.resume;
        cx.notify();
    }

    /// 添加文件资料：rfd 多选对话框（portal；对话框在专用线程开，结果走通道）。
    fn add_files(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .add_filter("支持的资料", &["md", "txt", "pdf", "docx", "pptx", "epub"])
                .set_title("选参考资料")
                .pick_files();
            tx.send(
                picked
                    .map(|paths| paths.into_iter().map(|p| p.display().to_string()).collect())
                    .unwrap_or_default(),
            )
            .ok();
        });
        cx.spawn(async move |this, cx| {
            // 对话框是模态交互：等结果，不轮询超时（用户关掉 = 空列表）。
            let files = cx
                .background_executor()
                .spawn(async move { rx.recv().unwrap_or_default() })
                .await;
            let _ = this.update(cx, |this, cx| {
                for f in files {
                    this.references
                        .push(ariadne_pipeline::research::ReferenceInput {
                            kind: "file".into(),
                            value: f,
                            title: None,
                            primary: false,
                        });
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_ref(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.references.len() {
            self.references.remove(index);
            cx.notify();
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let mut domain = self.input.read(cx).value().trim().to_string();
        if domain.is_empty() && self.resume {
            // 续跑：取最近领域；库级小 IO，内联做掉。
            match store::latest_domain(&store::state_db_path()) {
                Ok(d) => domain = d.name,
                Err(e) => {
                    self.finished = Some(Err(e));
                    cx.notify();
                    return;
                }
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
        let (tx, rx) = std::sync::mpsc::channel();
        let references = self.references.clone();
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

    /// 一行阶段清单：● 状态色 + 中文阶段名。
    fn stage_line(&self, idx: usize, pal: &theme::Palette) -> gpui::Div {
        let stage = Stage::ALL[idx];
        let (dot, color) = match self.stages[idx] {
            StageStatus::Pending => ("○", pal.fg_faint),
            StageStatus::Running => ("●", pal.accent),
            StageStatus::Done => ("●", pal.ok),
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .text_size(theme::fs(theme::FS_MD))
            .text_color(color)
            .child(format!("{dot} {}", stage_label(stage)))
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
            .child(
                Button::new("add-refs")
                    .label("添加资料")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.add_files(cx);
                    })),
            )
            .children(self.references.iter().enumerate().map(|(idx, r)| {
                let label = r.value.rsplit('/').next().unwrap_or(&r.value).to_string();
                div()
                    .id(gpui::ElementId::Name(format!("ref-{idx}").into()))
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .bg(pal.bg_soft)
                    .border_1()
                    .border_color(t.border)
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .cursor_pointer()
                    .child(format!("{label} ×"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.remove_ref(idx, cx);
                    }))
            }))
            .into_any_element()
    }
}

/// 阶段中文名（词表在 pipeline，呈现名在这层）。
fn stage_label(stage: Stage) -> &'static str {
    match stage {
        Stage::Disambiguate => "消歧",
        Stage::Plan => "研究计划",
        Stage::Investigate => "检索执行",
        Stage::Build => "构建",
        Stage::Spec => "分章规格",
        Stage::Deliver => "交付",
    }
}

impl Render for ResearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        let status_line = if self.running {
            div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.accent)
                .child("生成中…")
        } else if let Some(finished) = &self.finished {
            match finished {
                Ok(msg) => div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.ok)
                    .child(msg.clone()),
                Err(msg) => div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.error)
                    .child(msg.clone()),
            }
        } else {
            div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .child("六阶段：消歧 → 研究计划 → 检索执行 → 构建 → 分章规格 → 交付")
        };

        v_flex()
            .size_full()
            .child(self.controls(cx))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(status_line),
            )
            .child(
                v_flex()
                    .px_3()
                    .gap_1()
                    .children((0..Stage::ALL.len()).map(|idx| self.stage_line(idx, &pal))),
            )
            .child(
                div()
                    .id("research-log")
                    .flex_1()
                    .min_h_0()
                    .mx_3()
                    .my_2()
                    .p_2()
                    .rounded(px(theme::RADIUS_MD))
                    .bg(pal.bg_soft)
                    .overflow_y_scroll()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .children(
                        // 最新在上，直接可读；不用追滚动。
                        self.log.iter().rev().map(|line| div().child(line.clone())),
                    ),
            )
            .into_any_element()
    }
}
