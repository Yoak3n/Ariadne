//! 待发队列：生成中打下的下一条（按支线捕获，切卡不丢）。
//!
//! 纯逻辑，不碰 gpui；发送顺序、暂停、撤回都由这里决定。

use std::collections::VecDeque;

use ariadne_pipeline::chat::reference::ReferenceBlock;

/// 排队中的一条。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QueuedTurn {
    /// 用户这一轮说的话。
    pub message: String,
    /// 附带的引用块。
    pub references: Vec<ReferenceBlock>,
    /// 发到哪条支线（`None` = 发的时候新开一条）。
    pub branch: Option<String>,
    /// 队列 chip 上显示的一行（问题片段 + 目标支线）。
    pub label: String,
}

/// 待发队列。
#[derive(Debug, Default)]
pub(crate) struct TurnQueue {
    items: VecDeque<QueuedTurn>,
    paused: bool,
}

impl TurnQueue {
    pub(crate) fn enqueue(&mut self, item: QueuedTurn) {
        self.items.push_back(item);
    }

    /// 取下一条可发的；暂停或空时 `None`。
    pub(crate) fn pop_ready(&mut self) -> Option<QueuedTurn> {
        if self.paused {
            return None;
        }
        self.items.pop_front()
    }

    /// 撤回一条（按展示顺序的下标）。
    pub(crate) fn remove(&mut self, index: usize) -> Option<QueuedTurn> {
        self.items.remove(index)
    }

    pub(crate) fn pause(&mut self) {
        self.paused = true;
    }

    pub(crate) fn resume(&mut self) {
        self.paused = false;
    }

    pub(crate) fn paused(&self) -> bool {
        self.paused
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn items(&self) -> impl Iterator<Item = &QueuedTurn> {
        self.items.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(message: &str, branch: Option<&str>) -> QueuedTurn {
        QueuedTurn {
            message: message.into(),
            references: Vec::new(),
            branch: branch.map(str::to_string),
            label: message.into(),
        }
    }

    #[test]
    fn pops_in_send_order() {
        let mut queue = TurnQueue::default();
        queue.enqueue(item("第一句", Some("br_1")));
        queue.enqueue(item("第二句", None));
        assert_eq!(queue.pop_ready().unwrap().message, "第一句");
        assert_eq!(queue.pop_ready().unwrap().message, "第二句");
        assert!(queue.pop_ready().is_none());
    }

    #[test]
    fn paused_queue_does_not_pop() {
        let mut queue = TurnQueue::default();
        queue.enqueue(item("问", None));
        queue.pause();
        assert!(queue.pop_ready().is_none());
        assert_eq!(queue.len(), 1, "暂停不是丢弃");
        queue.resume();
        assert_eq!(queue.pop_ready().unwrap().message, "问");
    }

    #[test]
    fn remove_by_display_index() {
        let mut queue = TurnQueue::default();
        queue.enqueue(item("一", None));
        queue.enqueue(item("二", None));
        assert_eq!(queue.remove(0).unwrap().message, "一");
        assert_eq!(queue.items().next().unwrap().message, "二");
    }

    #[test]
    fn branch_is_captured_at_enqueue_time() {
        let mut queue = TurnQueue::default();
        queue.enqueue(item("在支线里问", Some("br_9")));
        assert_eq!(queue.pop_ready().unwrap().branch.as_deref(), Some("br_9"));
    }
}
