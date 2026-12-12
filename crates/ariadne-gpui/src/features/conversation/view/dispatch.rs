//! 队列派发：发送/排队后清空输入、起一条消息、本轮结束后取队首。

use gpui::{Context, Window};

use crate::features::conversation::queue::QueuedTurn;
use crate::features::conversation::view::turn::TurnLaunch;
use crate::features::conversation::ConversationView;
use crate::store;

impl ConversationView {
    /// 发送/排队后清空输入与引用块：它们属于那一条消息。
    pub(super) fn clear_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.references.clear();
        self.reference_menu_open = false;
        self.reference_error = None;
        self.file_path_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.file_lines_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.url_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    /// 起一条消息（直接发送或队列 flush 共用）；返回是否真的起轮。
    ///
    /// 失败（开支线被拒等）返回 false，调用方保留输入/队首，不丢用户的话。
    pub(super) fn start_queued(&mut self, item: QueuedTurn, cx: &mut Context<Self>) -> bool {
        let Some(domain) = self.domain.as_ref() else {
            return false;
        };
        let domain_name = domain.name.clone();
        let QueuedTurn {
            message,
            references,
            branch,
            label,
        } = item;
        let branch = match branch {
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
                        return false;
                    }
                }
            }
        };
        self.begin_turn(
            domain_name,
            branch,
            TurnLaunch {
                message,
                references,
                ask_term: None,
                target_label: Some(label),
            },
            cx,
        );
        true
    }

    /// 本轮结束后取队首自动发下一条；暂停/忙时不动。
    pub(super) fn flush_queue(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.queue.paused() {
            return;
        }
        let Some(item) = self.queue.items().next().cloned() else {
            return;
        };
        if self.start_queued(item, cx) {
            self.queue.pop_ready();
        } else {
            // 起不来（开支线被拒等）：暂停队首，别让它在后台反复撞。
            self.queue.pause();
        }
    }
}
