//! 应用壳：左侧可折叠导航 + 主区 + 右侧覆盖式抽屉。布局约束与 web 版一致
//! （AGENTS.md 前端节）：展开 15rem 起步、抽屉只覆盖、主区永远不挤——
//! 原先三栏常驻吃掉 733px 的教训在这里不许重演。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Entity, Render, Window};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex,
    sheet::Sheet,
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu,
        SidebarMenuItem, SidebarToggleButton,
    },
    v_flex, ActiveTheme,
};

use crate::features::conversation::ConversationView;
use crate::{theme, views::ViewId};

const SIDEBAR_W: f32 = 240.0; // 15rem，与 web 版展开默认一致

pub(crate) struct AppShell {
    view: ViewId,
    collapsed: bool,
    drawer_open: bool,
    conversation: Entity<ConversationView>,
}

impl AppShell {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let conversation = cx.new(|cx| ConversationView::new(window, cx));
        Self {
            view: ViewId::Conversation,
            collapsed: false,
            drawer_open: false,
            conversation,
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let pal = theme::dark_warm();

        v_flex()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.fg)
            .text_size(theme::fs(theme::FS_BASE))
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
                                other => crate::views::render_body(other),
                            }),
                    ),
            )
            .children(self.drawer_open.then(|| {
                Sheet::new(window, cx)
                    .size(px(480.)) // 30rem，与 web 版缺省一致；默认从右侧滑入
                    .resizable(true)
                    .title("资料")
                    .on_close(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.drawer_open = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .p_4()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.fg_dim)
                            .child("资料抽屉：11 表读侧随后接入"),
                    )
            }))
    }
}
