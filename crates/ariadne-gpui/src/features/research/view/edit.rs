//! 框架画布编辑：解析/导入/手搭、选中、改名、加节点、移动、删除、新建课程。
//!
//! 与 `actions` 的分工：这里只改本地草稿（落库前），不发起 LLM 调用。

use gpui::{AppContext, Context, Window};
use gpui_kit::component::input::{InputState, TextareaState};

use super::ResearchView;
use crate::features::research::draft::DraftTree;
use crate::features::research::state::{IntakeMode, Phase};
use crate::features::research::GraphChanged;
use crate::store;
use ariadne_pipeline::research::{parse_outline_document, parse_outline_file, FrameworkDraft};

impl ResearchView {
    /// 把本地草稿写回 `sessions/<slug>/draft.json`（重启后可恢复）。
    pub(super) fn persist_draft(&mut self, cx: &mut Context<Self>) {
        if !self.draft_editable {
            return;
        }
        let Some(domain) = self.domain_key(cx) else {
            return;
        };
        let Some(draft) = self.draft.as_ref() else {
            return;
        };
        let Ok(framework) = draft.to_framework() else {
            return;
        };
        let db_path = store::state_db_path();
        cx.background_executor()
            .spawn(async move { store::save_draft(&db_path, &domain, &framework).ok() })
            .detach();
    }

    /// 数据库编辑：后台执行 → 重读工作台 → 通知地图/资料刷新。
    pub(super) fn run_db_edit<F>(&mut self, op: F, cx: &mut Context<Self>)
    where
        F: FnOnce() -> Result<Option<String>, String> + Send + 'static,
    {
        let task = cx.background_executor().spawn(async move { op() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(select) => {
                    this.pending_select = select;
                    this.draft_error = None;
                    this.show_trash = false;
                    if let Some(current) = this.current.clone() {
                        this.load_workspace(current, cx);
                    }
                    cx.emit(GraphChanged);
                }
                Err(error) => {
                    this.draft_error = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn parse_outline_now(&mut self, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_string();
        let text = self.outline.read(cx).value().to_string();
        self.set_draft_from_text(&text, &title);
        self.persist_draft(cx);
        cx.notify();
    }

    /// 从文件导入（Markdown / OPML / FreeMind / XMind）。
    pub(super) fn import_outline(&mut self, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_string();
        let (tx, rx) = std::sync::mpsc::channel::<(String, Result<FrameworkDraft, String>)>();
        std::thread::spawn(move || {
            let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "大纲 / 思维导图",
                    &["md", "markdown", "txt", "opml", "mm", "xmind"],
                )
                .set_title("导入大纲或思维导图")
                .pick_file()
            else {
                return;
            };
            let result = parse_outline_file(&path, &title);
            tx.send((path.display().to_string(), result)).ok();
        });
        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { rx.recv().ok() })
                .await;
            let _ = this.update(cx, |this, cx| {
                match picked {
                    Some((_name, Ok(draft))) => {
                        this.set_draft(draft);
                        this.persist_draft(cx);
                    }
                    Some((name, Err(error))) => {
                        this.draft_error = Some(format!("{name} 解析失败：{error}"));
                    }
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_draft_from_text(&mut self, text: &str, title: &str) {
        match parse_outline_document(text, title) {
            Ok(draft) => self.set_draft(draft),
            Err(error) => self.draft_error = Some(error),
        }
    }

    fn set_draft(&mut self, draft: FrameworkDraft) {
        self.draft = Some(DraftTree::from_framework(&draft));
        self.draft_editable = true;
        self.mode = IntakeMode::Framework;
        self.phase = Phase::Grill;
        self.draft_error = None;
        self.selected = Some(self.draft.as_ref().expect("draft set").root.id.clone());
        self.canvas_fitted = false;
        self.pan = gpui::point(gpui::px(28.0), gpui::px(28.0));
        self.zoom = 1.0;
    }

    /// 空白手搭：只建根节点，之后在画布上加点。
    pub(super) fn manual_framework(&mut self, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_string();
        let title = if title.is_empty() {
            "新课程".to_string()
        } else {
            title
        };
        match DraftTree::from_title(&title) {
            Some(tree) => {
                self.selected = Some(tree.root.id.clone());
                self.draft = Some(tree);
                self.draft_editable = true;
                self.mode = IntakeMode::Framework;
                self.phase = Phase::Grill;
                self.draft_error = None;
                self.canvas_fitted = false;
                self.pan = gpui::point(gpui::px(28.0), gpui::px(28.0));
                self.zoom = 1.0;
            }
            None => self.draft_error = Some("课程名要 2–24 字".to_string()),
        }
        self.persist_draft(cx);
        cx.notify();
    }

    /// 选中节点。
    pub(super) fn select_node(&mut self, id: String, cx: &mut Context<Self>) {
        if self.move_mode.is_some() {
            self.apply_move(id, cx);
            return;
        }
        self.selected = Some(id);
        self.confirm_delete = None;
        cx.notify();
    }

    /// 开始改名（在画布卡片上内联输入）。
    pub(super) fn begin_rename(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(label) = self
            .draft
            .as_ref()
            .and_then(|draft| draft.find(&id))
            .map(|node| node.label.clone())
        else {
            return;
        };
        self.rename_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("节点名")
                .default_value(label)
        });
        self.rename_input
            .update(cx, |input, cx| input.focus(window, cx));
        self.rename = Some(id);
        cx.notify();
    }

    /// 提交改名。
    pub(super) fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.rename.clone() else {
            return;
        };
        let label = self.rename_input.read(cx).value().trim().to_string();
        if label.is_empty() {
            self.draft_error = Some("节点名不能为空".to_string());
            cx.notify();
            return;
        }
        if !self.draft_editable {
            if self.current.is_none() {
                return;
            }
            let db_path = store::state_db_path();
            self.rename = None;
            self.run_db_edit(
                move || store::rename_node(&db_path, &id, &label).map(|_| None),
                cx,
            );
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        match draft.rename(&id, &label) {
            Ok(()) => {
                self.rename = None;
                self.draft_error = None;
            }
            Err(error) => self.draft_error = Some(error),
        }
        cx.notify();
    }

    /// 取消改名。
    pub(super) fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.rename = None;
        cx.notify();
    }

    /// 加子节点（选中节点下；没选中就挂根）。
    pub(super) fn add_child(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parent = self
            .selected
            .clone()
            .or_else(|| self.draft.as_ref().map(|draft| draft.root.id.clone()));
        let Some(parent) = parent else {
            return;
        };
        if !self.draft_editable {
            let Some(current) = self.current.clone() else {
                self.draft_error = Some("先选一门课".to_string());
                cx.notify();
                return;
            };
            let db_path = store::state_db_path();
            let domain = current.id.clone();
            self.run_db_edit(
                move || store::add_node(&db_path, &domain, "新节点", Some(&parent), None).map(Some),
                cx,
            );
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        match draft.add_child(&parent, "新节点") {
            Ok(id) => {
                self.selected = Some(id.clone());
                self.confirm_delete = None;
                self.begin_rename(id, window, cx);
            }
            Err(error) => self.draft_error = Some(error),
        }
        self.persist_draft(cx);
        cx.notify();
    }

    /// 加同级节点。
    pub(super) fn add_sibling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else {
            self.draft_error = Some("先选一个节点".to_string());
            cx.notify();
            return;
        };
        if !self.draft_editable {
            let Some(draft) = self.draft.as_ref() else {
                return;
            };
            let Some(parent) = draft.parent_of(&id).map(|node| node.id.clone()) else {
                self.draft_error = Some("根节点没有同级；请加子节点".to_string());
                cx.notify();
                return;
            };
            let before = draft.next_sibling(&id);
            let Some(current) = self.current.clone() else {
                self.draft_error = Some("先选一门课".to_string());
                cx.notify();
                return;
            };
            let db_path = store::state_db_path();
            let domain = current.id.clone();
            self.run_db_edit(
                move || {
                    store::add_node(
                        &db_path,
                        &domain,
                        "新节点",
                        Some(&parent),
                        before.as_deref(),
                    )
                    .map(Some)
                },
                cx,
            );
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        match draft.add_sibling(&id, "新节点") {
            Ok(new_id) => {
                self.selected = Some(new_id.clone());
                self.confirm_delete = None;
                self.begin_rename(new_id, window, cx);
            }
            Err(error) => self.draft_error = Some(error),
        }
        self.persist_draft(cx);
        cx.notify();
    }

    /// 删除选中节点（第一次点变成确认，第二次删）。
    pub(super) fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if self.confirm_delete.as_deref() != Some(id.as_str()) {
            self.confirm_delete = Some(id);
            cx.notify();
            return;
        }
        if !self.draft_editable {
            if self.current.is_none() {
                return;
            }
            let db_path = store::state_db_path();
            self.confirm_delete = None;
            self.run_db_edit(
                move || store::retire_node(&db_path, &id, "用户在工作台撤下").map(|_| None),
                cx,
            );
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        match draft.remove(&id) {
            Ok(()) => {
                self.selected = Some(draft.root.id.clone());
                self.confirm_delete = None;
                self.draft_error = None;
            }
            Err(error) => self.draft_error = Some(error),
        }
        self.persist_draft(cx);
        cx.notify();
    }

    /// 进入「点目标节点完成移动」模式。
    pub(super) fn start_move(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if self.draft.as_ref().is_some_and(|draft| draft.root.id == id) {
            self.draft_error = Some("根节点不能移动".to_string());
            cx.notify();
            return;
        }
        self.move_mode = Some(id);
        self.draft_error = None;
        cx.notify();
    }

    /// 点目标节点：把移动模式里的节点挂过去。
    pub(super) fn apply_move(&mut self, target: String, cx: &mut Context<Self>) {
        let Some(id) = self.move_mode.take() else {
            return;
        };
        if !self.draft_editable {
            if self.current.is_none() {
                return;
            }
            let db_path = store::state_db_path();
            self.run_db_edit(
                move || store::reparent_node(&db_path, &id, Some(&target)).map(|_| None),
                cx,
            );
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        match draft.reparent(&id, &target) {
            Ok(()) => {
                self.selected = Some(id);
                self.draft_error = None;
            }
            Err(error) => self.draft_error = Some(error),
        }
        self.persist_draft(cx);
        cx.notify();
    }

    /// 同级上移 / 下移。
    pub(super) fn move_selected(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if !self.draft_editable {
            if self.current.is_none() {
                return;
            }
            let db_path = store::state_db_path();
            self.run_db_edit(
                move || store::move_sibling(&db_path, &id, up).map(|_| None),
                cx,
            );
            return;
        }
        if let Some(draft) = self.draft.as_mut() {
            draft.move_sibling(&id, up);
        }
        self.persist_draft(cx);
        cx.notify();
    }

    /// 展开/收起回收站（数据库课程）。
    pub(super) fn toggle_trash(&mut self, cx: &mut Context<Self>) {
        self.show_trash = !self.show_trash;
        if !self.show_trash {
            cx.notify();
            return;
        }
        let Some(current) = self.current.clone() else {
            return;
        };
        let db_path = store::state_db_path();
        let domain = current.id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { store::trash(&db_path, &domain) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(trash) => {
                        this.trash = trash.nodes;
                        this.draft_error = None;
                    }
                    Err(error) => this.draft_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 从回收站恢复一个节点。
    pub(super) fn restore_from_trash(&mut self, id: String, cx: &mut Context<Self>) {
        let db_path = store::state_db_path();
        self.run_db_edit(move || store::restore_node(&db_path, &id).map(|_| None), cx);
    }

    /// 新建课程：清空工作台，回到入口。
    pub(super) fn new_course(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.current = None;
        self.snapshot = None;
        self.specs.clear();
        self.draft = None;
        self.drag_hidden.clear();
        self.draft_editable = false;
        self.goal = cx.new(|cx| InputState::new(window, cx).placeholder("我想学 …（一句话目标）"));
        self.title = cx.new(|cx| InputState::new(window, cx).placeholder("课程名（2–24 字）"));
        self.outline = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("粘贴大纲：Markdown 标题或缩进列表；也可以直接在画布上搭")
                .auto_grow(4, 10)
        });
        self.refs = super::references::ReferenceDrafts::new(window, cx);
        self.chat.clear();
        self.brief = None;
        self.brief_md = None;
        self.question = None;
        self.finished = None;
        self.error = None;
        self.draft_error = None;
        self.selected = None;
        self.pending_select = None;
        self.show_trash = false;
        self.trash.clear();
        self.completion = None;
        self.completion_running = false;
        self.mode = IntakeMode::Goal;
        self.phase = Phase::Intake;
        self.canvas_fitted = false;
        cx.notify();
    }
}
