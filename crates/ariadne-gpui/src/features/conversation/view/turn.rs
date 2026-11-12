//! 会话视图的「跑一轮」：发送 / 术语追问 / 铺实时状态 / 事件轮询 / 轮末收尾。
//!
//! 状态与载入在 `state.rs`；这里只碰「一次轮的生命周期」。

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use ariadne_pipeline::chat::tree::TRUNK_ID;
use gpui::{AppContext, Context, Window};
use gpui_kit::component::input::InputState;

use super::ConversationView;
use crate::features::conversation::actions::{self as chat_actions, ChatEvent, TurnOutcome};
use crate::features::conversation::card_meta;
use crate::features::conversation::live::LiveTurn;
use crate::store;

/// 一次支线轮的入参：消息 / 术语追问二选一；`target_label` 给占位卡与右栏的抬头。
struct TurnLaunch {
    message: String,
    ask_term: Option<String>,
    target_label: Option<String>,
}

impl ConversationView {
    /// 发送：选中支线里跑一轮；没选中 = 自动开新支线（支线不命名，名字取第一句）。
    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

        // 发送目标跟着选中走：支线里说就在那条支线；主干上说就**在末尾开一条新支线**
        // （web 版「从某一轮开分支」同一语义，只是这里不必先点按钮）。
        let branch = match self.selected_branch.clone() {
            Some(id) => Some(id),
            None => {
                // 开新支线是文件级小 IO，内联做掉，随后的轮直接进这条支线。
                let db_path = store::state_db_path();
                let dir = store::chat_session_dir(&db_path, &domain_name);
                match ariadne_pipeline::chat::branch::open_branch(
                    &dir,
                    &domain_name,
                    "",
                    None,
                    None,
                ) {
                    Ok(id) => {
                        // 占位卡按「这一轮落在哪条支线」定位：支线得先出现在树里
                        // （web 版 `openBranchAt` 先重载会话树再发同一顺序）。
                        self.reload(cx);
                        Some(id)
                    }
                    Err(e) => {
                        self.notice = Some(format!("开支线失败: {e}"));
                        cx.notify();
                        return;
                    }
                }
            }
        };
        // 占位卡 / 右栏的抬头：有现成支线就用它的可读名，刚开的新支线用这一句兜底。
        let where_label = self
            .selected_branch
            .as_ref()
            .and_then(|id| self.branches.iter().find(|b| &b.id == id))
            .map(|b| b.label.clone())
            .or_else(|| Some(card_meta::snippet(&message, 12)));

        self.begin_turn(
            domain_name,
            branch,
            TurnLaunch {
                message,
                ask_term: None,
                target_label: where_label,
            },
            window,
            cx,
        );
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
        let term_label = card_meta::snippet(&term, 12);
        match ariadne_pipeline::chat::branch::open_branch(
            &dir,
            &domain_name,
            &term_label,
            None,
            None,
        ) {
            Ok(id) => {
                self.selected_branch = Some(id.clone());
                // 支线先进树，占位卡才能落在它那一列（先开再问的**顺序要求**）。
                self.reload(cx);
                self.begin_turn(
                    domain_name,
                    Some(id),
                    TurnLaunch {
                        message: String::new(),
                        ask_term: Some(term),
                        target_label: Some(term_label),
                    },
                    window,
                    cx,
                );
            }
            Err(e) => {
                self.notice = Some(format!("开支线失败: {e}"));
                cx.notify();
            }
        }
    }

    /// 开一轮：订阅通道、铺实时状态、重建输入、起轮询。
    fn begin_turn(
        &mut self,
        domain_name: String,
        branch: Option<String>,
        launch: TurnLaunch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let TurnLaunch {
            message,
            ask_term,
            target_label,
        } = launch;
        // 这一轮落进哪条支线，发送目标就停在哪儿——下一句继续在这条支线里说，
        // 而不是又开一条新的（新支线只在主干上发送时自动开一次）。
        self.selected_branch = branch.clone();
        // 新卡片从发出去那一刻就存在：占位卡按这条支线定位，右栏读的就是这一轮。
        // 术语追问（`ask_term`）的问题由管线组装，这里没有「你问的那句」。
        let user = ask_term.is_none().then(|| message.clone());
        self.live.start(branch.clone(), target_label, user);
        self.reviewing = false;
        self.retrying = None;
        // 实时面刚挂上：贴底两三帧，等滚动范围量出来。
        self.live_follow_frames = 2;
        self.live_stuck = true;
        self.live_seen_len = 0;
        self.focus_turn = None;

        let (tx, rx) = std::sync::mpsc::channel();
        chat_actions::run_turn(&domain_name, &message, branch, ask_term, tx);
        self.busy = true;
        self.notice = None;
        // 编辑器核没有便捷 set_value：发送后重建输入实体（焦点损失可接受）。
        self.input = cx.new(|cx| InputState::new(window, cx).placeholder("在这条支线里问……"));
        self.start_poll(rx, domain_name, cx);
        cx.notify();
    }

    /// 轮询通道：增量上屏，审批弹条，整轮结束重载树。
    /// `turn_domain` 是发起时的课程：切课后旧轮的事件一律丢弃。
    pub(super) fn start_poll(
        &mut self,
        rx: Receiver<ChatEvent>,
        turn_domain: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| loop {
            let stale = this
                .read_with(cx, |this, _| {
                    this.domain.as_ref().map(|d| d.name.as_str()) != Some(turn_domain.as_str())
                })
                .unwrap_or(true);
            if stale {
                break;
            }
            match rx.try_recv() {
                Ok(ChatEvent::Broker(broker)) => {
                    let _ = this.update(cx, |this, _cx| {
                        this.broker = Some(broker);
                    });
                }
                Ok(ChatEvent::Approval(prompt)) => {
                    let _ = this.update(cx, |this, cx| {
                        // 全权模式再兜一层：审批事件到队列的这一刻也读标记，
                        // 免得「刚打开开关、提示已在路上」时多弹一条。
                        // `always_ask` 的（提权 / 关机 / 起 shell）照常展示。
                        if store::read_full_access() && !prompt.always_ask {
                            if let Some(broker) = &this.broker {
                                broker.resolve(&prompt.call_id, true);
                            }
                        } else {
                            this.pending_approval = Some(prompt);
                            cx.notify();
                        }
                    });
                }
                Ok(ChatEvent::Delta(s)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.live.push_delta(&s);
                        cx.notify();
                    });
                }
                Ok(ChatEvent::Activity(activity)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.live.push_activity(&activity);
                        cx.notify();
                    });
                }
                Ok(ChatEvent::Phase(phase)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.live.set_phase(phase);
                        cx.notify();
                    });
                }
                Ok(ChatEvent::Done(result)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.busy = false;
                        this.retrying = None;
                        this.broker = None;
                        this.pending_approval = None;
                        let landed = match result {
                            Ok(outcome) => outcome_turn_id(&outcome),
                            Err(e) => {
                                this.notice = Some(e);
                                None
                            }
                        };
                        // 轮末阅读位置跟着新卡走（web 版 focusLastTurn）；
                        // 用户在等待期翻看别的卡时别把他抢回来。
                        if !this.reviewing {
                            this.focus_turn = landed;
                        }
                        this.reviewing = false;
                        // 增量只是等待期间的显示：真卡片已经进了投影。
                        this.live = LiveTurn::default();
                        this.live_follow_frames = 0;
                        this.live_stuck = true;
                        this.live_seen_len = 0;
                        this.reload(cx);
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
}

/// 一轮产物的新卡 id（`{branch}#t{turn}`；读不回轮号时为 `None`）。
fn outcome_turn_id(outcome: &TurnOutcome) -> Option<String> {
    let chat = match outcome {
        TurnOutcome::Chat(chat) => chat.as_ref(),
        TurnOutcome::Section(turn) => &turn.chat,
    };
    let turn = chat.turn?;
    let branch = chat.branch.as_deref().unwrap_or(TRUNK_ID);
    Some(format!("{branch}#t{turn}"))
}
