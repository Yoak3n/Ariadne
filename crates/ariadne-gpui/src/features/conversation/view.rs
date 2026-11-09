//! 线② 会话视图：状态与编排（载入 / 发送 / 生成中轮询）。画布渲染在 `canvas.rs`，
//! 布局纯函数在 `layout.rs`，动作执行在 `actions.rs`。

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode};
use ariadne_pipeline::db::DomainRow;
use gpui::prelude::*;
use gpui::{div, px, AppContext, ClickEvent, Context, Entity, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};

use crate::features::conversation::actions::{self, ChatEvent};
use crate::features::conversation::canvas;
use crate::features::conversation::layout::{self, Layout};
use crate::{store, theme};

/// 可发言的支线（未折叠）。
struct OpenBranch {
    id: String,
    label: String,
}

pub(crate) struct ConversationView {
    domain: Option<DomainRow>,
    tree: Option<SessionNode>,
    layout: Layout,
    error: Option<String>,
    loading: bool,
    input: Entity<InputState>,
    branches: Vec<OpenBranch>,
    /// 选中的支线；`None` = 发送时自动开新支线（label 取消息前缀）。
    selected_branch: Option<String>,
    busy: bool,
    pending_reply: String,
    pending_activity: Vec<String>,
    pending_target: Option<String>,
}

impl ConversationView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("在这条支线里问……"));
        Self {
            domain: None,
            tree: None,
            layout: Layout::default(),
            error: None,
            loading: true,
            input,
            branches: Vec::new(),
            selected_branch: None,
            busy: false,
            pending_reply: String::new(),
            pending_activity: Vec::new(),
            pending_target: None,
        }
        .with_reload(cx)
    }

    /// 启动一次后台载入（首帧与每轮结束后共用）。
    fn with_reload(self, cx: &mut Context<Self>) -> Self {
        let load = cx
            .background_executor()
            .spawn(async { store::load_conversation() });
        cx.spawn(async move |this, cx| {
            let loaded = load.await;
            let _ = this.update(cx, |this, cx| {
                this.apply(loaded);
                cx.notify();
            });
        })
        .detach();
        self
    }

    fn apply(&mut self, loaded: store::ConversationLoad) {
        self.loading = false;
        self.domain = loaded.domain;
        match loaded.tree {
            Ok(tree) => {
                self.layout = layout::conversation_layout(&tree);
                self.branches = open_branches(&tree);
                if let Some(sel) = &self.selected_branch {
                    if !self.branches.iter().any(|b| &b.id == sel) {
                        self.selected_branch = None;
                    }
                }
                if self.selected_branch.is_none() {
                    self.selected_branch = self.branches.first().map(|b| b.id.clone());
                }
                self.tree = Some(tree);
                self.error = None;
            }
            Err(e) => {
                self.tree = None;
                self.layout = Layout::default();
                self.error = Some(e);
            }
        }
    }

    fn select_branch(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.selected_branch = id;
        cx.notify();
    }

    /// 发送：选中支线里跑一轮；没选中 = 自动开新支线（label 取消息前缀）。
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.error.is_some() {
            return;
        }
        let Some(domain) = self.domain.as_ref() else {
            return;
        };
        let message = self.input.read(cx).value().trim().to_string();
        if message.is_empty() {
            return;
        }
        let domain_name = domain.name.clone();

        let branch = match self.selected_branch.clone() {
            Some(id) => Some(id),
            None => {
                // 开新支线是文件级小 IO，内联做掉，随后的轮直接进这条支线。
                let db_path = store::state_db_path();
                let dir = store::chat_session_dir(&db_path, &domain_name);
                let label = canvas::snippet(&message, 12);
                match ariadne_pipeline::chat::branch::open_branch(
                    &dir,
                    &domain_name,
                    &label,
                    None,
                    None,
                ) {
                    Ok(id) => Some(id),
                    Err(e) => {
                        self.error = Some(format!("开支线失败: {e}"));
                        cx.notify();
                        return;
                    }
                }
            }
        };

        self.begin_turn(domain_name, message, branch, None, window, cx);
    }

    /// 术语追问：自动开一条支线（label = 术语）→ 管线组装可见问题 → 讲完落卡。
    /// 支线**先开再问**（等待期的占位卡落进那一列），与桌面端同口径。
    pub(crate) fn ask_term(&mut self, term: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.error.is_some() {
            return;
        }
        let Some(domain) = self.domain.as_ref() else {
            return;
        };
        let domain_name = domain.name.clone();
        let db_path = store::state_db_path();
        let dir = store::chat_session_dir(&db_path, &domain_name);
        match ariadne_pipeline::chat::branch::open_branch(
            &dir,
            &domain_name,
            &canvas::snippet(&term, 12),
            None,
            None,
        ) {
            Ok(id) => {
                self.selected_branch = Some(id.clone());
                self.begin_turn(domain_name, String::new(), Some(id), Some(term), window, cx);
            }
            Err(e) => {
                self.error = Some(format!("开支线失败: {e}"));
                cx.notify();
            }
        }
    }

    /// 开一轮：订阅通道、清生成中条、重建输入、起轮询。
    fn begin_turn(
        &mut self,
        domain_name: String,
        message: String,
        branch: Option<String>,
        ask_term: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        actions::run_turn(&domain_name, &message, branch.clone(), ask_term, tx);
        self.busy = true;
        self.pending_reply.clear();
        self.pending_activity.clear();
        self.pending_target = branch;
        // 编辑器核没有便捷 set_value：发送后重建输入实体（焦点损失可接受）。
        self.input = cx.new(|cx| InputState::new(window, cx).placeholder("在这条支线里问……"));
        self.start_poll(rx, cx);
        cx.notify();
    }

    /// 轮询通道：增量上屏，整轮结束重载树。
    fn start_poll(&mut self, rx: Receiver<ChatEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            match rx.try_recv() {
                Ok(ChatEvent::Delta(s)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.pending_reply.push_str(&s);
                        cx.notify();
                    });
                }
                Ok(ChatEvent::Activity(line)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.pending_activity.push(line);
                        if this.pending_activity.len() > 200 {
                            this.pending_activity.remove(0);
                        }
                        cx.notify();
                    });
                }
                Ok(ChatEvent::Done(result)) => {
                    let err = result.err();
                    let loaded = cx
                        .background_executor()
                        .spawn(async { store::load_conversation() });
                    let _ = this.update(cx, |this, cx| {
                        this.busy = false;
                        this.pending_target = None;
                        if let Some(e) = err {
                            this.error = Some(e);
                        }
                        cx.notify();
                    });
                    let loaded = loaded.await;
                    let _ = this.update(cx, |this, cx| {
                        this.apply(loaded);
                        cx.notify();
                    });
                    break;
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

    /// 底部输入区：支线选择 chips + 输入框 + 发送。
    fn composer(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::dark_warm();
        let t = cx.theme().clone();

        let chips = if self.branches.is_empty() {
            vec![div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .child("还没有支线——第一次发送会自动开出")
                .into_any_element()]
        } else {
            let mut chips: Vec<gpui::AnyElement> = self
                .branches
                .iter()
                .map(|b| {
                    let id = b.id.clone();
                    let selected = self.selected_branch.as_deref() == Some(b.id.as_str());
                    div()
                        .id(gpui::ElementId::Name(id.clone().into()))
                        .px_2()
                        .py_0p5()
                        .rounded(px(theme::RADIUS_SM))
                        .text_size(theme::fs(theme::FS_XS))
                        .cursor_pointer()
                        .when(selected, |d| d.bg(pal.accent).text_color(pal.bg))
                        .when(!selected, |d| {
                            d.bg(pal.bg_soft)
                                .text_color(pal.fg_dim)
                                .border_1()
                                .border_color(t.border)
                        })
                        .child(canvas::snippet(&b.label, 10))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.select_branch(Some(id.clone()), cx);
                        }))
                        .into_any_element()
                })
                .collect();
            chips.push(
                div()
                    .id("new-branch")
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .text_size(theme::fs(theme::FS_XS))
                    .cursor_pointer()
                    .when(self.selected_branch.is_none(), |d| {
                        d.bg(pal.accent).text_color(pal.bg)
                    })
                    .when(self.selected_branch.is_some(), |d| {
                        d.bg(pal.bg_soft).text_color(pal.fg_dim)
                    })
                    .child("＋ 新支线")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.select_branch(None, cx);
                    }))
                    .into_any_element(),
            );
            chips
        };

        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .border_t_1()
            .border_color(t.border)
            .flex_wrap()
            .children(chips)
            .child(Input::new(&self.input).flex_1().min_w(px(160.)))
            .child(
                Button::new("send")
                    .label("发送")
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.send(window, cx);
                    })),
            )
            .into_any_element()
    }
}

/// 收集未折叠的支线（树序）。
fn open_branches(node: &SessionNode) -> Vec<OpenBranch> {
    let mut out = Vec::new();
    for child in &node.children {
        if child.kind == NodeKind::Branch {
            if child.closed.is_none() {
                out.push(OpenBranch {
                    id: child.id.clone(),
                    label: if child.label.is_empty() {
                        child.id.clone()
                    } else {
                        child.label.clone()
                    },
                });
            }
            out.extend(open_branches(child));
        }
    }
    out
}

impl Render for ConversationView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::dark_warm();

        if let Some(err) = self.error.clone() {
            return v_flex()
                .size_full()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(pal.error)
                        .text_size(theme::fs(theme::FS_MD))
                        .child(err),
                )
                .into_any_element();
        }
        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取会话中…")
                .into_any_element();
        }

        let header = v_flex()
            .px_3()
            .py_2()
            .gap_0p5()
            .child(
                div().text_size(theme::fs(theme::FS_LG)).child(
                    self.domain
                        .as_ref()
                        .map(|d| d.title.clone())
                        .unwrap_or_default(),
                ),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(format!(
                        "{} 轮 · {} 条支线",
                        self.layout.turns.len(),
                        self.layout.branches.len()
                    )),
            );

        let body = match self.tree.as_ref() {
            Some(tree) => canvas::render(tree, &self.layout, &pal),
            None => gpui::div().flex_1().into_any_element(),
        };

        v_flex()
            .size_full()
            .child(header)
            .child(body)
            .when(self.busy, |d| {
                d.child(canvas::render_pending(
                    self.pending_target.as_deref(),
                    &self.pending_reply,
                    &self.pending_activity,
                    &pal,
                ))
            })
            .child(self.composer(cx))
            .into_any_element()
    }
}
