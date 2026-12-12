//! 应用壳：左侧可折叠导航 + 主区 + 右侧覆盖式抽屉。布局约束与 web 版一致
//! （AGENTS.md 前端节）：展开 15rem 起步、抽屉只覆盖、主区永远不挤——
//! 原先三栏常驻吃掉 733px 的教训在这里不许重演。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, CursorStyle, DragMoveEvent, Entity, Render, Window};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    h_flex,
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarMenu, SidebarMenuItem,
        SidebarToggleButton,
    },
    v_flex, ActiveTheme,
};

mod delete;

use crate::courses::CourseSwitcher;
use crate::features::check::CheckView;
use crate::features::conversation::ConversationView;
use crate::features::graph::{GraphEditRequested, GraphView, NodeSelected};
use crate::features::research::{GraphChanged, ResearchFinished, ResearchView};
use crate::features::state::{MaterialSelected, ReaderView, ShowInMap, SnapshotView, TermAsked};
use crate::{store, theme};

const SIDEBAR_W: f32 = 240.0; // 15rem，与 web 版展开默认一致

/// 视图词表：四个视图对应 web 版 features。资料是右侧抽屉，不占主区。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewId {
    Conversation,
    Graph,
    Check,
    Research,
}

impl ViewId {
    pub(crate) const ALL: [ViewId; 4] = [
        ViewId::Conversation,
        ViewId::Graph,
        ViewId::Check,
        ViewId::Research,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            ViewId::Conversation => "会话",
            ViewId::Graph => "知识地图",
            ViewId::Check => "费曼检查",
            ViewId::Research => "生成",
        }
    }
}

/// 抽屉内容模式：11 表读侧 ↔ 材料阅读窗。
///
/// 轮详情**不在这里**：它是会话视图自带的常驻右栏（不可关、不覆盖画布）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawerMode {
    State,
    Reader,
}

/// 抽屉左缘拖拽的载荷（只做标记，不带数据）。
struct DrawerDrag;

/// 拖拽时跟随指针的占位（1px，视觉上不喧宾夺主）。
struct DragIndicator;

impl Render for DragIndicator {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(1.)).h(px(1.))
    }
}

pub(crate) struct AppShell {
    view: ViewId,
    collapsed: bool,
    /// 全权模式：命令不再逐条确认（`sudo` / `rm -rf /` 等仍被拒）。落盘、重启保留。
    full_access: bool,
    /// 课程列表与当前选中（切课的唯一真源；各视图只收推下来的领域）。
    courses: CourseSwitcher,
    drawer_open: bool,
    drawer_mode: DrawerMode,
    /// 抽屉宽度（可拖，20–46rem 与 web 版同区间）。
    drawer_w: f32,
    conversation: Entity<ConversationView>,
    state: Entity<SnapshotView>,
    reader: Entity<ReaderView>,
    research: Entity<ResearchView>,
    check: Entity<CheckView>,
    graph: Entity<GraphView>,
    /// 事件订阅保活（掉 = 收不到材料选中）。
    _subscriptions: Vec<gpui::Subscription>,
}

impl AppShell {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let conversation = cx.new(|cx| ConversationView::new(window, cx));
        let state = cx.new(|_| SnapshotView::new());
        let reader = cx.new(|_| ReaderView::new());
        let research = cx.new(|cx| ResearchView::new(window, cx));
        let check = cx.new(|cx| CheckView::new(window, cx));
        let graph = cx.new(|_| GraphView::new());
        let subscriptions = vec![
            cx.subscribe_in(&state, window, |this, _, ev: &MaterialSelected, _, cx| {
                this.drawer_mode = DrawerMode::Reader;
                this.reader.update(cx, |r, cx| r.load(ev.clone(), cx));
                cx.notify();
            }),
            cx.subscribe_in(&state, window, |this, _, ev: &TermAsked, window, cx| {
                this.view = ViewId::Conversation;
                this.conversation
                    .update(cx, |c, cx| c.ask_term(ev.term.clone(), window, cx));
                cx.notify();
            }),
            // 地图点节 → 右侧资料切到这一节（结构归地图，内容归资料）
            cx.subscribe_in(&graph, window, |this, _, ev: &NodeSelected, _, cx| {
                this.drawer_open = true;
                this.drawer_mode = DrawerMode::State;
                this.state
                    .update(cx, |s, cx| s.select_node(ev.node_id.clone(), cx));
                cx.notify();
            }),
            // 地图里「编辑框架」→ 切到生成工作台；编辑只在工作台画布，避免两个编辑器
            cx.subscribe(&graph, |this, _, _: &GraphEditRequested, cx| {
                this.view = ViewId::Research;
                this.drawer_open = false;
                let domain = this.courses.current.clone();
                this.research
                    .update(cx, |view, cx| view.set_current(domain, cx));
                cx.notify();
            }),
            // 资料里「在地图中查看」→ 切回地图并定位这一节
            cx.subscribe_in(&state, window, |this, _, ev: &ShowInMap, _, cx| {
                this.view = ViewId::Graph;
                this.drawer_open = false;
                this.graph.update(cx, |g, cx| g.reveal(&ev.node_id, cx));
                cx.notify();
            }),
            // 生成结束：列表刷新并切到新课程（失败也刷一次，别停在旧状态）
            cx.subscribe(&research, |this, _, ev: &ResearchFinished, cx| {
                this.reload_courses(ev.ok.then(|| ev.domain.clone()), cx);
            }),
            // 工作台改了框架：地图与资料抽屉重读快照。
            cx.subscribe(&research, |this, _, _: &GraphChanged, cx| {
                this.graph.update(cx, |view, cx| view.reload(cx));
                this.state.update(cx, |view, cx| view.reload(cx));
                cx.notify();
            }),
        ];
        let mut this = Self {
            view: ViewId::Conversation,
            collapsed: false,
            full_access: store::read_full_access(),
            courses: CourseSwitcher::new(),
            drawer_open: false,
            drawer_mode: DrawerMode::State,
            drawer_w: 480.0,
            conversation,
            state,
            reader,
            research,
            check,
            graph,
            _subscriptions: subscriptions,
        };
        this.reload_courses(None, cx);
        this
    }

    /// 起一次课程列表读取（首帧 / 生成结束后共用）。`preferred` 是刚跑完的需求名。
    fn reload_courses(&mut self, preferred: Option<String>, cx: &mut Context<Self>) {
        let task = cx.background_executor().spawn(async {
            let db_path = store::state_db_path();
            (store::domains(&db_path), store::read_last_domain())
        });
        cx.spawn(async move |this, cx| {
            let (domains, saved) = task.await;
            let _ = this.update(cx, |this, cx| {
                match domains {
                    Ok(list) => {
                        this.courses
                            .apply(list, saved.as_deref(), preferred.as_deref());
                        this.push_course(cx);
                    }
                    Err(e) => {
                        this.courses.error = Some(e);
                        // 首屏读库就失败：让视图退出「读取中」，别一直转圈。
                        if this.courses.current.is_none() {
                            this.push_course(cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 把当前课程推给各视图（切课的唯一出口）。
    fn push_course(&mut self, cx: &mut Context<Self>) {
        let domain = self.courses.current.clone();
        self.conversation
            .update(cx, |v, cx| v.set_domain(domain.clone(), cx));
        self.state
            .update(cx, |v, cx| v.set_domain(domain.clone(), cx));
        self.check
            .update(cx, |v, cx| v.set_domain(domain.clone(), cx));
        self.graph
            .update(cx, |v, cx| v.set_domain(domain.clone(), cx));
        self.research.update(cx, |v, cx| v.set_current(domain, cx));
    }

    /// 课程选择器展开/收起。
    pub(crate) fn toggle_courses(&mut self, cx: &mut Context<Self>) {
        self.courses.open = !self.courses.open;
        cx.notify();
    }

    /// 全权模式开关：命令不再逐条确认（灾难性命令仍被策略直接拒）。
    /// 状态落盘、重启保留；打开时顺手放行当前正挡着的审批条。
    fn toggle_full_access(&mut self, cx: &mut Context<Self>) {
        self.full_access = !self.full_access;
        store::write_full_access(self.full_access);
        if self.full_access {
            self.conversation
                .update(cx, |view, cx| view.allow_pending_approval(cx));
        }
        cx.notify();
    }

    /// 收起态点课程图标：展开侧栏并摊开列表。
    pub(crate) fn expand_courses(&mut self, cx: &mut Context<Self>) {
        self.collapsed = false;
        self.courses.open = true;
        cx.notify();
    }

    /// 点选一门课：换当前、记住选择、推给各视图。
    pub(crate) fn switch_course(&mut self, id: &str, cx: &mut Context<Self>) {
        self.courses.open = false;
        if !self.courses.select(id) {
            cx.notify();
            return;
        }
        // 旧课程的材料不再对应当前课程（轮详情由会话视图自己清）。
        self.drawer_mode = DrawerMode::State;
        let id = id.to_string();
        cx.background_executor()
            .spawn(async move { store::write_last_domain(&id) })
            .detach();
        self.push_course(cx);
        cx.notify();
    }

    fn menu(&self, cx: &Context<Self>) -> SidebarMenu {
        let items: Vec<SidebarMenuItem> = ViewId::ALL
            .map(|id| {
                SidebarMenuItem::new(id.title())
                    .icon(icon_of(id))
                    .active(self.view == id)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.view = id;
                        cx.notify();
                    }))
            })
            .into_iter()
            .collect();
        SidebarMenu::new().children(items)
    }
}

/// 视图 → Lucide 图标。放独立 fn 而不是 ViewId 的方法：图标是壳的呈现选择，
/// 不属于视图词表（views.rs 不该依赖 icon 组件）；也不能挂在 IconName 上
/// （外部类型，孤儿规则）。
fn icon_of(id: ViewId) -> IconName {
    match id {
        ViewId::Conversation => IconName::MessagesSquare,
        ViewId::Graph => IconName::Network,
        ViewId::Check => IconName::SquareCheckBig,
        ViewId::Research => IconName::Compass,
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let pal = theme::palette(cx.theme().is_dark());

        v_flex()
            .id("app-root")
            .size_full()
            .bg(pal.bg)
            .text_color(pal.fg)
            .text_size(theme::fs(theme::FS_BASE))
            // 抽屉拖拽：根元素收 move（bounds = 整窗），右缘距离即抽屉宽。
            .on_drag_move::<DrawerDrag>(cx.listener(
                |this, e: &DragMoveEvent<DrawerDrag>, _, cx| {
                    let width = (e.bounds.right() - e.event.position.x).as_f32();
                    this.drawer_w = width.clamp(320.0, 736.0);
                    cx.notify();
                },
            ))
            .child(
                h_flex()
                    .size_full()
                    .min_h_0()
                    .child(
                        Sidebar::new("ariadne-sidebar")
                            .collapsible(SidebarCollapsible::Icon)
                            .collapsed(self.collapsed)
                            .w(px(SIDEBAR_W))
                            .header(self.courses.render(self.collapsed, cx))
                            .child(SidebarGroup::new("学习").child(self.menu(cx)))
                            .footer(SidebarFooter::new().child("gpui")),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(pal.bg)
                            .child(
                                // 主区顶条：折叠开关 + 视图标题 + 资料抽屉开关
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .border_b_1()
                                    .border_color(t.border)
                                    .child(
                                        SidebarToggleButton::new()
                                            .collapsed(self.collapsed)
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, _, cx| {
                                                    this.collapsed = !this.collapsed;
                                                    cx.notify();
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(theme::fs(theme::FS_LG))
                                            .child(self.view.title()),
                                    )
                                    // 全权模式：命令免逐条确认（灾难性命令仍被策略直接拒）。
                                    .child({
                                        let mut button = Button::new("toggle-full-access")
                                            .label(if self.full_access {
                                                "完全访问 · 开"
                                            } else {
                                                "完全访问 · 关"
                                            })
                                            .tooltip(
                                                "开启后命令不再逐条确认；sudo / rm -rf / 等灾难性命令仍会被拦截",
                                            )
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, _, cx| {
                                                    this.toggle_full_access(cx)
                                                },
                                            ));
                                        if self.full_access {
                                            button = button.warning();
                                        }
                                        button
                                    })
                                    // 占位：把「资料」顶到最右。`flex_1` 必须落在空 div 上，
                                    // 直接串在顶条自己身上会让顶条平分窗口高度（标题沉到半屏、内容被压到下半），
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .id("toggle-drawer")
                                            .text_color(pal.accent)
                                            .text_size(theme::fs(theme::FS_SM))
                                            .cursor_pointer()
                                            .child("资料")
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, _, cx| {
                                                    // 打开时总是回到资料本身，别停在轮详情/阅读窗。
                                                    if !this.drawer_open {
                                                        this.drawer_mode = DrawerMode::State;
                                                    }
                                                    this.drawer_open = !this.drawer_open;
                                                    cx.notify();
                                                },
                                            )),
                                    ),
                            )
                            .child(match self.view {
                                ViewId::Conversation => {
                                    self.conversation.clone().into_any_element()
                                }
                                ViewId::Check => self.check.clone().into_any_element(),
                                ViewId::Graph => self.graph.clone().into_any_element(),
                                ViewId::Research => self.research.clone().into_any_element(),
                            }),
                    ),
            )
            .when(self.drawer_open, |d| {
                let title = match self.drawer_mode {
                    DrawerMode::State => "资料",
                    DrawerMode::Reader => "资料 · 阅读",
                };
                d.child(
                    // 非模态抽屉：只占自己的矩形，不铺遮罩层——
                    // 点画布上的其他卡直接切换详情，不必先点空白收抽屉。
                    v_flex()
                        .id("drawer-panel")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(px(self.drawer_w))
                        .bg(pal.bg_raised)
                        .border_l_1()
                        .border_color(t.border)
                        .shadow_xl()
                        // 只挡自己矩形内的鼠标：后面画布的拖动/缩放不能从抽屉里漏进来
                        // （否则拖抽屉宽度时画布跟着平移）。
                        .occlude()
                        .child(
                            // 左缘拖拽手柄（6px 热区，压在边上）
                            div()
                                .id("drawer-resize")
                                .absolute()
                                .left(px(-3.))
                                .top_0()
                                .bottom_0()
                                .w(px(6.))
                                .cursor(CursorStyle::ResizeLeftRight)
                                .occlude()
                                .on_drag(DrawerDrag, |_, _, _, cx| cx.new(|_| DragIndicator)),
                        )
                        .child(
                            // 头：标题 + 收起
                            h_flex()
                                .items_center()
                                .justify_between()
                                .px_3()
                                .py_2()
                                .border_b_1()
                                .border_color(t.border)
                                .child(
                                    div()
                                        .text_size(theme::fs(theme::FS_MD))
                                        .text_color(pal.fg)
                                        .child(title),
                                )
                                .child(Button::new("drawer-close").icon(IconName::X).on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.drawer_open = false;
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(match self.drawer_mode {
                            DrawerMode::State => self.state.clone().into_any_element(),
                            DrawerMode::Reader => v_flex()
                                .size_full()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    div()
                                        .id("reader-back")
                                        .px_3()
                                        .pt_2()
                                        .text_size(theme::fs(theme::FS_XS))
                                        .text_color(pal.accent)
                                        .cursor_pointer()
                                        .child("← 返回")
                                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.drawer_mode = DrawerMode::State;
                                            cx.notify();
                                        })),
                                )
                                .child(self.reader.clone())
                                .into_any_element(),
                        }),
                )
            })
            // 删除确认盖在最上层（含抽屉之上）
            .when(self.courses.delete.open, |d| {
                d.child(self.courses.render_delete(cx))
            })
    }
}
