//! 学习状态跨视图刷新：会话 / 检查结束后，地图、资料、检查各自重读快照。

use gpui::Context;

use super::AppShell;
use crate::features::check::CheckFinished;
use crate::features::conversation::LearningChanged;

impl AppShell {
    pub fn subscribe_learning(&mut self, cx: &mut Context<Self>) {
        let conversation = self.conversation.clone();
        let check = self.check.clone();

        // 一轮学习结束：地图 / 资料 / 检查各自重读（会话树自己已经重载）。
        let learning = cx.subscribe(&conversation, |this, _, _: &LearningChanged, cx| {
            this.graph.update(cx, |view, cx| view.reload(cx));
            this.state.update(cx, |view, cx| view.reload(cx));
            this.check.update(cx, |view, cx| view.reload(cx));
            cx.notify();
        });
        // 检查判定落库：生命周期 / 待补 / 信号变了，地图与资料跟着刷新。
        let finished = cx.subscribe(&check, |this, _, _: &CheckFinished, cx| {
            this.graph.update(cx, |view, cx| view.reload(cx));
            this.state.update(cx, |view, cx| view.reload(cx));
            cx.notify();
        });

        self._subscriptions.push(learning);
        self._subscriptions.push(finished);
    }
}
