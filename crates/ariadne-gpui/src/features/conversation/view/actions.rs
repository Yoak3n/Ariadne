//! 会话视图的动作：开支线 / 主线开讲 / 视口适配 / 卡片悬停。
//!
//! 与 `controls.rs` 同形：字段是 `pub(super)`（定义在 `state.rs`），
//! 方法按调用方标 `pub(super)`（渲染层）或 `pub(crate)`（画布）。

use gpui::{Context, Window};

use ariadne_pipeline::chat::section::SectionTarget;

use super::ConversationView;
use crate::features::conversation::{actions, canvas, card_meta};
use crate::store;

impl ConversationView {
    /// 以某一轮为基开一条支线并切过去（`parent` = 父支线 id，`None` = 主干；
    /// `fork_seq` = 从哪一轮分叉）。
    pub(crate) fn open_branch_at(
        &mut self,
        parent: Option<String>,
        fork_seq: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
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
            "",
            parent.as_deref(),
            fork_seq,
        ) {
            Ok(id) => {
                self.notice = None;
                self.selected_branch = Some(id);
                self.reload(cx);
            }
            Err(e) => self.notice = Some(format!("开支线失败: {e}")),
        }
        cx.notify();
    }

    /// 主线推进：空会话从当前位置开讲，有轮次后按阅读序推进到下一节。
    pub(super) fn next_section(&mut self, cx: &mut Context<Self>) {
        let target = if self.has_turns() {
            SectionTarget::Next
        } else {
            // 生成图谱时 `path_state` 已经落在建议起点的第一章：那是位置、不是讲过。
            // 空会话直接走 Next 会跳过它（「开始第一节课」却从第二章开讲）。
            SectionTarget::StartHere
        };
        self.start_section(target, cx);
    }

    /// 重试本节：只续跑失败的开讲轮（不重收束、不推进节点）。
    pub(crate) fn retry_section(&mut self, cx: &mut Context<Self>) {
        self.start_section(SectionTarget::Retry, cx);
    }

    fn start_section(&mut self, target: SectionTarget, cx: &mut Context<Self>) {
        if self.busy || self.error.is_some() {
            return;
        }
        let Some(domain) = self.domain.as_ref() else {
            return;
        };
        let domain_name = domain.name.clone();
        // 重试是原地续跑失败的那一轮：画布把那张卡就地显示成生成中，不新占一格。
        let retrying = if matches!(&target, SectionTarget::Retry) {
            self.tree
                .as_ref()
                .and_then(card_meta::last_trunk_turn)
                .map(|node| node.id.clone())
        } else {
            None
        };
        let (tx, rx) = std::sync::mpsc::channel();
        actions::run_section(domain_name.clone(), target, tx);
        self.busy = true;
        self.notice = None;
        // 换节轮落在主干：占位卡在主干下一格；收束阶段靠 `phase` 报层数。
        self.live.start(None, None, None);
        self.reviewing = false;
        self.retrying = retrying;
        // 实时面刚挂上：贴底两三帧，等滚动范围量出来。
        self.live_follow_frames = 2;
        self.live_stuck = true;
        self.live_seen_len = 0;
        self.focus_turn = None;
        self.start_poll(rx, domain_name, cx);
        cx.notify();
    }

    /// 「适应窗口」：交还自动适配，下一次渲染按内容包围盒摆正。
    pub(super) fn fit_view(&mut self, cx: &mut Context<Self>) {
        self.user_moved = false;
        self.fit_pending = true;
        self.fit_retry = 0;
        cx.notify();
    }

    /// 渲染前把待办适配做掉：视口量到了就算，量不到再等一帧（最多三次）。
    pub(super) fn settle_view(&mut self, window: &mut Window) {
        // 占位卡出现 / 消失 / 换格：画布内容范围变了，没被用户动过视野就重新适配。
        // 否则点「下一节」后新卡落在视野外，看着像什么都没发生
        // （web 版 `watch(canvas.count, fitIfAuto)` 同口径）。
        let spot = self.pending_spot().map(|spot| (spot.col, spot.row));
        if spot != self.last_spot {
            self.last_spot = spot;
            if !self.user_moved {
                self.fit_pending = true;
                self.fit_retry = 0;
            }
        }
        if !self.fit_pending {
            return;
        }
        if self.user_moved {
            self.fit_pending = false;
            return;
        }
        let Some(content) = canvas::content_box(&self.layout, self.pending_spot().as_ref()) else {
            self.fit_pending = false;
            return;
        };
        let bounds = self.viewport.bounds();
        let view_w = f32::from(bounds.size.width);
        let view_h = f32::from(bounds.size.height);
        if let Some((zoom, pan)) = crate::pan::fit(view_w, view_h, content) {
            self.zoom = zoom;
            self.pan = pan;
            self.fit_pending = false;
        } else if self.fit_retry < 3 {
            // 首帧布局还没量出视口尺寸：再要一帧，等布局结果。
            self.fit_retry += 1;
            window.request_animation_frame();
        } else {
            self.fit_pending = false;
        }
    }

    /// 右栏实时面的贴底跟随：切回实时先强制贴几帧，其后只在本就贴底时跟随
    /// （用户往上翻看时不抢位置——与 web `DocStream` 的「离底 32px 内」同口径）。
    pub(super) fn follow_live_scroll(&mut self, window: &mut Window) {
        if !self.following_live() {
            return;
        }
        let max = self.live_scroll.max_offset().y;
        let offset = self.live_scroll.offset().y;
        let near_bottom = max - offset <= gpui::px(32.0);
        // 内容有没有变长：长高了就贴底（只靠 offset 判会把「刚长出来」误判成
        // 「用户翻上去了」——新长的那一段把离底距离撑大了）。
        let len = self.live.reply.len() + self.live.activity.len();
        let grew = len != self.live_seen_len;
        self.live_seen_len = len;

        let follow = self.live_follow_frames > 0 || (self.live_stuck && grew) || near_bottom;
        if follow {
            self.live_scroll.set_offset(gpui::point(gpui::px(0.0), max));
            self.live_stuck = true;
        } else {
            // 用户往上翻看：松开跟随，后面的增量不把他拽回来。
            self.live_stuck = false;
        }
        if self.live_follow_frames > 0 {
            self.live_follow_frames -= 1;
            // 新挂上的实时面第一帧量不到滚动范围：再来一帧。
            if self.live_follow_frames > 0 {
                window.request_animation_frame();
            }
        }
    }

    /// 拖分隔条：改右栏占会话视图的宽度比例（与 web 版分栏同手感）。
    pub(super) fn set_pane_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        let next = ratio.clamp(0.28, 0.65);
        if (next - self.pane_ratio).abs() > f32::EPSILON {
            self.pane_ratio = next;
            cx.notify();
        }
    }

    /// 记录鼠标停在的轮卡（悬停才露出「分支」）；只在实际变化时重绘。
    pub(crate) fn set_card_hovered(&mut self, id: &str, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            if self.hovered_card.as_deref() != Some(id) {
                self.hovered_card = Some(id.to_string());
                cx.notify();
            }
        } else if self.hovered_card.as_deref() == Some(id) {
            self.hovered_card = None;
            cx.notify();
        }
    }
}
