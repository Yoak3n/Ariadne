//! 线① 交互工作台：状态与生命周期。
//!
//! 入口（目标 / 框架）→ 澄清对话 → 可编辑框架画布 → 生成/补齐 → 复核。
//! 编排全部走 `ariadne-pipeline`；这里只做参数映射、事件归约与呈现。
//!
//! 子模块可见父模块私有字段（`actions` 放动作，`render` 放布局，`intake` / `framework`
//! / `conversation` / `review` / `progress` 各管一屏）。

mod actions;
mod conversation;
mod edit;
mod events;
mod framework;
mod intake;
mod progress;
mod questions;
mod references;
mod render;
mod review;
mod shimmer;

use std::sync::Arc;

use ariadne_pipeline::db::{ChapterSpecRow, DomainRow, Snapshot};
use ariadne_pipeline::research::{LearningBrief, RevisionPlanResult};
use ariadne_pipeline::run::Stage;
use gpui::{point, px, AppContext, Context, Entity, EventEmitter, Point, ScrollHandle, Window};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};

use crate::features::research::actions::PendingQuestions;
use crate::features::research::draft::{DraftTree, DropZone};
use crate::features::research::state::{ChatEntry, IntakeMode, Phase, StageStatus};
use crate::features::research::view::questions::AskFormCard;
use crate::pan::PanState;
use crate::store;

/// 一次生成收尾：壳据此刷新课程列表（成功时切到新课程）。
pub struct ResearchFinished {
    /// 本次发起时填的学习需求（= 课程稳定键）。
    pub domain: String,
    pub ok: bool,
}

/// 工作台改了图谱：壳据此刷新地图 / 资料抽屉。
pub struct GraphChanged;

/// 一次拖拽的落点：目标卡、新父节点、段落与被拖节点的最终落点偏移。
#[derive(Clone)]
pub struct DropTarget {
    /// 目标卡片 id。
    pub target: String,
    /// 松手后挂在谁下面（子节点落点是目标卡；前/后落点是目标的父节点）。
    pub parent: String,
    /// 落点段落：前面 / 后面 / 成为子节点。
    pub zone: DropZone,
    /// 被拖节点相对目标卡片的最终偏移（内容坐标，来自试算布局）。
    pub offset: (f32, f32),
}

pub struct ResearchView {
    /// 当前选中课程。
    pub current: Option<DomainRow>,
    /// 发起生成时的需求（收尾事件带出去）。
    pub started_domain: Option<String>,
    pub phase: Phase,
    pub mode: IntakeMode,

    // 入口输入
    pub goal: Entity<InputState>,
    pub title: Entity<InputState>,
    pub outline: Entity<TextareaState>,

    // 框架画布
    pub draft: Option<DraftTree>,
    /// 草稿可编辑（手搭/导入/agent 草稿）；数据库已有课程只读。
    pub draft_editable: bool,
    pub draft_error: Option<String>,
    pub selected: Option<String>,
    pub rename: Option<String>,
    pub rename_input: Entity<InputState>,
    pub move_mode: Option<String>,
    pub confirm_delete: Option<String>,
    pub pan: Point<gpui::Pixels>,
    pub zoom: f32,
    pub pan_drag: Option<PanState>,
    pub canvas_handle: ScrollHandle,
    pub canvas_fitted: bool,
    /// 左栏是否收起（窄窗口时给对话让位）。
    pub framework_collapsed: bool,
    /// 左栏宽度占比（分隔条拖动，0.25–0.7）。
    pub left_ratio: f32,

    // 澄清
    pub chat: Vec<ChatEntry>,
    pub chat_input: Entity<TextareaState>,
    pub chat_scroll: ScrollHandle,
    pub brief: Option<LearningBrief>,
    pub brief_md: Option<String>,
    pub grill_running: bool,

    // 提问卡
    pub question: Option<AskFormCard>,

    // 生成
    pub running: bool,
    pub fill_running: bool,
    /// 修改方案（干跑通过后等用户应用）。
    pub completion: Option<RevisionPlanResult>,
    pub completion_running: bool,
    pub stages: [StageStatus; Stage::ALL.len()],
    pub notes: Vec<String>,
    pub notes_scroll: ScrollHandle,
    /// 运行状态抽屉是否展开（只在运行中）。
    pub progress_open: bool,
    /// 抽屉高度占右栏的比例（拖上边缘调整）。
    pub progress_ratio: f32,
    pub finished: Option<Result<String, String>>,
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub pending: Option<Arc<PendingQuestions>>,

    // 参考资料
    pub refs: references::ReferenceDrafts,

    // 复核
    pub snapshot: Option<Snapshot>,
    pub specs: Vec<ChapterSpecRow>,
    /// 数据库编辑后要选中的新节点（载入快照后补选）。
    pub pending_select: Option<String>,
    pub show_trash: bool,
    pub trash: Vec<ariadne_pipeline::db::RetiredNode>,
    /// 拖拽落点（官方 drag 协议的 on_drag_move 维护）。
    pub drop_target: Option<DropTarget>,
    /// 拖拽中被原位隐藏的节点（被拖节点 + 其后代）。
    pub drag_hidden: Vec<String>,
    pub loading: bool,
    pub error: Option<String>,
    /// 入口/复核页的滚动位置。
    pub page_scroll: ScrollHandle,
}

impl EventEmitter<ResearchFinished> for ResearchView {}
impl EventEmitter<GraphChanged> for ResearchView {}

impl ResearchView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let goal = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("我想学 …（一句话目标，如：两周内上手 Python 异步编程）")
        });
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("课程名（2–24 字）"));
        let outline = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("粘贴大纲：Markdown 标题或缩进列表；也可以直接在画布上搭")
                .auto_grow(4, 10)
        });
        let chat_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("回答 / 修改要求…（Enter 发送，Shift+Enter 换行）")
                .submit_on_enter(true)
                .auto_grow(1, 5)
        });
        let this = Self {
            current: None,
            started_domain: None,
            phase: Phase::Intake,
            mode: IntakeMode::Goal,
            goal,
            title,
            outline,
            draft: None,
            draft_editable: false,
            draft_error: None,
            selected: None,
            rename: None,
            rename_input: cx.new(|cx| InputState::new(window, cx).placeholder("节点名")),
            move_mode: None,
            confirm_delete: None,
            pan: point(px(28.0), px(28.0)),
            zoom: 1.0,
            pan_drag: None,
            canvas_handle: ScrollHandle::default(),
            canvas_fitted: false,
            framework_collapsed: false,
            left_ratio: 0.5,
            chat: Vec::new(),
            chat_input,
            chat_scroll: ScrollHandle::default(),
            brief: None,
            brief_md: None,
            grill_running: false,
            question: None,
            running: false,
            fill_running: false,
            completion: None,
            completion_running: false,
            stages: [StageStatus::Pending; Stage::ALL.len()],
            notes: Vec::new(),
            notes_scroll: ScrollHandle::default(),
            progress_open: false,
            progress_ratio: progress::DEFAULT_RATIO,
            finished: None,
            cancel: None,
            pending: None,
            refs: references::ReferenceDrafts::new(window, cx),
            snapshot: None,
            specs: Vec::new(),
            pending_select: None,
            show_trash: false,
            trash: Vec::new(),
            drop_target: None,
            drag_hidden: Vec::new(),
            loading: false,
            error: None,
            page_scroll: ScrollHandle::default(),
        };
        // Enter 发送；Shift+Enter 由 `submit_on_enter` 保留为换行。
        cx.subscribe_in(
            &this.chat_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = event {
                    this.send_message(window, cx);
                }
            },
        )
        .detach();
        this
    }

    /// 壳切课：载入该课程的工作台（有节点 → 复核；有草稿/brief → 澄清）。
    ///
    /// 跑着的时候只更新 `current`，不打断在跑的 run。
    pub fn set_current(&mut self, domain: Option<DomainRow>, cx: &mut Context<Self>) {
        // 跑着的时候壳切课：工作台继续停在发起的那门课，收尾后由壳重新推一次。
        if self.busy() {
            return;
        }
        self.current = domain.clone();
        match domain {
            Some(domain) => self.load_workspace(domain, cx),
            None => {
                self.phase = Phase::Intake;
                self.draft = None;
                self.drag_hidden.clear();
                self.draft_editable = false;
                self.brief = None;
                self.brief_md = None;
                self.snapshot = None;
                self.specs.clear();
                self.chat.clear();
                self.error = None;
                cx.notify();
            }
        }
    }

    /// 有一次生成/澄清在跑（删课程前由壳询问）。
    pub fn busy(&self) -> bool {
        self.running || self.grill_running || self.fill_running || self.completion_running
    }

    /// 本次运行的稳定键：目标输入 > 当前课程 > 草稿标题。
    fn domain_key(&self, cx: &Context<Self>) -> Option<String> {
        let goal = self.goal.read(cx).value().trim().to_string();
        if !goal.is_empty() {
            return Some(goal);
        }
        if let Some(current) = &self.current {
            if !current.name.trim().is_empty() {
                return Some(current.name.clone());
            }
        }
        self.draft
            .as_ref()
            .map(|draft| draft.title.trim().to_string())
            .filter(|title| !title.is_empty())
    }

    /// 载入一门课程的工作台数据。
    pub fn load_workspace(&mut self, domain: DomainRow, cx: &mut Context<Self>) {
        let expected = domain.id.clone();
        let db_path = store::state_db_path();
        self.loading = true;
        self.error = None;
        self.finished = None;
        self.notes.clear();
        self.phase = Phase::Intake;
        self.draft = None;
        self.drag_hidden.clear();
        self.draft_editable = false;
        self.chat.clear();
        self.question = None;
        self.completion = None;
        self.completion_running = false;
        let task = cx
            .background_executor()
            .spawn(async move { store::workspace_data(&db_path, &domain) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // 载入期间又切了课：旧课程的工作台不能盖回来。
                if this.current.as_ref().map(|domain| domain.id.as_str()) != Some(expected.as_str())
                {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(data) => {
                        this.snapshot = Some(data.snapshot.clone());
                        this.specs = data.specs.clone();
                        this.brief_md = data.brief.clone();
                        this.brief = None;
                        if let Some(tree) = DraftTree::from_snapshot(&data.snapshot) {
                            this.draft = Some(tree);
                            this.draft_editable = false;
                        } else if let Some(draft) = data.draft.as_ref() {
                            this.draft = Some(DraftTree::from_framework(draft));
                            this.draft_editable = true;
                            this.mode = IntakeMode::Framework;
                        }
                        if let Some(md) = &data.grill_md {
                            this.chat = crate::features::research::state::parse_transcript(md);
                            if this.chat.is_empty() {
                                this.chat.push(ChatEntry::system("已载入上次的澄清记录"));
                            }
                        }
                        this.phase = crate::features::research::state::phase_for(
                            this.snapshot.as_ref().is_some_and(|s| !s.nodes.is_empty()),
                            this.draft.is_some(),
                            this.brief_md.is_some() || data.grill_md.is_some(),
                        );
                        if this.phase == Phase::Review {
                            this.chat.push(ChatEntry::system(
                                "这门课已有框架与规格；直接说想怎么改，agent 会先出改动方案。",
                            ));
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        this.error = Some(error);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// 只重读分章规格（补规格后更新复核计数，不动画布/聊天）。
    pub fn refresh_specs(&mut self, cx: &mut Context<Self>) {
        let Some(domain) = self.current.clone() else {
            return;
        };
        let db_path = store::state_db_path();
        let expected = domain.id.clone();
        let domain_id = domain.id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { store::specs(&db_path, &domain_id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.current.as_ref().map(|domain| domain.id.as_str()) != Some(expected.as_str())
                {
                    return;
                }
                if let Ok(specs) = result {
                    this.specs = specs;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 画布首次显示时自动适配内容（用户自己动过就不再抢视野）。
    pub fn fit_canvas(&mut self, cx: &mut Context<Self>) {
        if self.canvas_fitted {
            return;
        }
        let Some(draft) = self.draft.as_ref() else {
            return;
        };
        let layout = crate::features::research::draft::layout(&draft.root);
        let bounds = self.canvas_handle.bounds();
        let view_w: f32 = bounds.size.width.into();
        let view_h: f32 = bounds.size.height.into();
        if view_w > 1.0 && view_h > 1.0 {
            if let Some((zoom, pan)) =
                crate::pan::fit(view_w, view_h, (0.0, 0.0, layout.width, layout.height))
            {
                self.zoom = zoom;
                self.pan = pan;
                self.canvas_fitted = true;
                cx.notify();
            }
        }
    }
}
