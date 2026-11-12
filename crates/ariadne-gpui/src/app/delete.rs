//! 课程删除的壳编排：确认框开合、忙碌拦截、后台删库行与文件。
//!
//! 只管流程，不画界面（确认框在 `courses.rs::render_delete`）也不碰文件细节
//! （`store::delete_course`）。作为 `app` 的子模块，可见壳的私有字段与重载入口。

use gpui::Context;

use super::AppShell;
use crate::store;

impl AppShell {
    /// 打开删除确认：先记下忙碌原因，节点/卡片计数在后台读。
    pub(crate) fn open_delete(&mut self, cx: &mut Context<Self>) {
        let Some(domain) = self.courses.current.clone() else {
            return;
        };
        self.courses.delete.open = true;
        self.courses.delete.target = Some(domain.clone());
        self.courses.delete.busy = false;
        self.courses.delete.error = None;
        self.courses.delete.overview = None;
        self.courses.delete.blocked = self.delete_blocked(cx);
        let id = domain.id;
        let task = cx.background_executor().spawn(async move {
            store::snapshot(&store::state_db_path(), &id)
                .ok()
                .map(|s| s.overview)
        });
        cx.spawn(async move |this, cx| {
            let overview = task.await;
            let _ = this.update(cx, |this, _| this.courses.delete.overview = overview);
        })
        .detach();
        cx.notify();
    }

    /// 关掉删除确认；删除请求在跑时关不掉。
    pub(crate) fn close_delete(&mut self, cx: &mut Context<Self>) {
        if self.courses.delete.busy {
            return;
        }
        self.courses.delete.open = false;
        self.courses.delete.target = None;
        cx.notify();
    }

    /// 确认删除：后台删库行与文件，成功后重选剩下那门。
    pub(crate) fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        if self.courses.delete.busy {
            return;
        }
        let Some(domain) = self.courses.delete.target.clone() else {
            return;
        };
        if let Some(why) = self.delete_blocked(cx) {
            self.courses.delete.blocked = Some(why);
            cx.notify();
            return;
        }
        self.courses.delete.busy = true;
        self.courses.delete.error = None;
        let deleted_id = domain.id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { store::delete_course(&domain) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.courses.delete.busy = false;
                match result {
                    Ok(()) => {
                        this.courses.delete.open = false;
                        this.courses.delete.target = None;
                        // 当前若还是被删的那门：清掉后让重选回落到上次/最新
                        if this
                            .courses
                            .current
                            .as_ref()
                            .is_some_and(|c| c.id == deleted_id)
                        {
                            this.courses.current = None;
                        }
                        this.reload_courses(None, cx);
                    }
                    Err(e) => this.courses.delete.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// 上课 / 检查 / 生成中不允许删课程（与桌面端命令层同口径）。
    fn delete_blocked(&self, cx: &Context<Self>) -> Option<String> {
        if self.research.read_with(cx, |v, _| v.busy()) {
            return Some("生成任务正在跑，先停止再删课程".into());
        }
        if self.conversation.read_with(cx, |v, _| v.busy()) {
            return Some("正在上课，结束之后再删课程".into());
        }
        if self.check.read_with(cx, |v, _| v.busy()) {
            return Some("正在检查，结束之后再删课程".into());
        }
        None
    }
}
