//! 应用壳：左侧可折叠导航 + 主区 + 右侧覆盖式抽屉。布局约束与 web 版一致
//! （AGENTS.md 前端节）：展开 15rem 起步、抽屉只覆盖、主区永远不挤——
//! 原先三栏常驻吃掉 733px 的教训在这里不许重演。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, CursorStyle, DragMoveEvent, Entity, Render, Window};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{
    h_flex,
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu,
        SidebarMenuItem, SidebarToggleButton,
    },
    v_flex, ActiveTheme,
};

use crate::features::check::CheckView;
use crate::features::conversation::{ConversationView, TurnDetail, TurnSelected};
use crate::features::graph::GraphView;
use crate::features::research::ResearchView;
use crate::features::state::{MaterialSelected, ReaderView, SnapshotView, TermAsked};
use crate::theme;

const SIDEBAR_W: f32 = 240.0; // 15rem，与 web 版展开默认一致

/// 视图词表：五个视图对应 web 版五个 features。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewId {
    Conversation,
    Graph,
    Check,
    State,
    Research,
}

impl ViewId {
    pub(crate) const ALL: [ViewId; 5] = [
        ViewId::Conversation,
        ViewId::Graph,
        ViewId::Check,
        ViewId::State,
        ViewId::Research,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            ViewId::Conversation => "会话",
            ViewId::Graph => "知识地图",
            ViewId::Check => "费曼检查",
            ViewId::State => "状态",
            ViewId::Research => "生成",
        }
    }
}

/// 抽屉内容模式：11 表读侧 ↔ 材料阅读窗。
#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawerMode {
    State,
    Reader,
    /// 轮详情（点会话卡进入；主阅读面）。
    Turn,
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
    drawer_open: bool,
    drawer_mode: DrawerMode,
    /// 抽屉宽度（可拖，20–46rem 与 web 版同区间）。
    drawer_w: f32,
    conversation: Entity<ConversationView>,
    state: Entity<SnapshotView>,
    reader: Entity<ReaderView>,
    turn_detail: Entity<TurnDetail>,
    research: Entity<ResearchView>,
    check: Entity<CheckView>,
    graph: Entity<GraphView>,
    /// 事件订阅保活（掉 = 收不到材料选中）。
    _subscriptions: Vec<gpui::Subscription>,
}

impl AppShell {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let conversation = cx.new(|cx| ConversationView::new(window, cx));
        let state = cx.new(SnapshotView::new);
        let reader = cx.new(|_| ReaderView::new());
        let turn_detail = cx.new(|_| TurnDetail::new());
        let research = cx.new(|cx| ResearchView::new(window, cx));
        let check = cx.new(|cx| CheckView::new(window, cx));
        let graph = cx.new(GraphView::new);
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
            // 点卡 → 右侧抽屉切「轮详情」（主阅读面，不是底栏）
            cx.subscribe_in(
                &conversation,
                window,
                |this, _, ev: &TurnSelected, _, cx| {
                    this.drawer_open = true;
                    this.drawer_mode = DrawerMode::Turn;
                    this.turn_detail
                        .update(cx, |d, cx| d.load(ev.node.clone(), cx));
                    cx.notify();
                },
            ),
        ];
        Self {
            view: ViewId::Conversation,
            collapsed: false,
            drawer_open: true, // TEMP-VERIFY
            drawer_mode: DrawerMode::State,
            drawer_w: 480.0,
            conversation,
            state,
            reader,
            turn_detail,
            research,
            check,
            graph,
            _subscriptions: subscriptions,
        }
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
        ViewId::State => IconName::LibraryBig,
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
                            .header(SidebarHeader::new().child("Ariadne"))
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
                                    .flex_1()
                                    .child(
                                        div()
                                            .id("toggle-drawer")
                                            .text_color(pal.accent)
                                            .text_size(theme::fs(theme::FS_SM))
                                            .cursor_pointer()
                                            .child("资料")
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, _, cx| {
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
                                ViewId::State => self.state.clone().into_any_element(),
                                ViewId::Research => self.research.clone().into_any_element(),
                            }),
                    ),
            )
            .when(self.drawer_open, |d| {
                let title = match self.drawer_mode {
                    DrawerMode::State => "资料",
                    DrawerMode::Reader => "资料 · 阅读",
                    DrawerMode::Turn => "轮详情",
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
                            DrawerMode::Turn => self.turn_detail.clone().into_any_element(),
                        }),
                )
            })
    }
}
