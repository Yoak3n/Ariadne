//! 侧栏导航：视图词表、学习菜单、设置入口。
//!
//! 从壳里拆出来只为控制单文件长度；这里仍只做呈现与视图切换，不碰业务数据。

use gpui::prelude::*;
use gpui::{px, ClickEvent, Context};
use gpui_kit::assets::IconName;
use gpui_kit::component::sidebar::{SidebarFooter, SidebarMenu, SidebarMenuItem};
use gpui_kit::component::{h_flex, ActiveTheme as _};

use crate::app::AppShell;
use crate::theme;

/// 视图词表：四个学习视图 + 设置。资料是右侧抽屉，不占主区。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewId {
    Conversation,
    Graph,
    Check,
    Research,
    Settings,
}

impl ViewId {
    pub const ALL: [ViewId; 4] = [
        ViewId::Conversation,
        ViewId::Graph,
        ViewId::Check,
        ViewId::Research,
    ];

    pub fn title(self) -> &'static str {
        match self {
            ViewId::Conversation => "会话",
            ViewId::Graph => "知识地图",
            ViewId::Check => "费曼检查",
            ViewId::Research => "生成",
            ViewId::Settings => "设置",
        }
    }
}

impl AppShell {
    /// 学习视图菜单（设置不在其中：它是常驻工具入口，放在侧栏底部）。
    pub fn menu(&self, cx: &Context<Self>) -> SidebarMenu {
        let items: Vec<SidebarMenuItem> = ViewId::ALL
            .map(|id| {
                SidebarMenuItem::new(id.title())
                    .icon(icon_of(id))
                    .active(self.view == id)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.view = id;
                        // 进入地图时再对一次快照：漏掉的事件也在这里补上。
                        if id == ViewId::Graph {
                            this.graph.update(cx, |view, cx| view.reload(cx));
                        }
                        cx.notify();
                    }))
            })
            .into_iter()
            .collect();
        SidebarMenu::new().children(items)
    }

    /// 侧栏底部设置入口；收起态只留齿轮。
    pub fn footer(&self, cx: &mut Context<Self>) -> SidebarFooter {
        let pal = theme::palette(cx.theme().is_dark());
        SidebarFooter::new().child(
            h_flex()
                .id("settings-entry")
                .w_full()
                .items_center()
                .gap_2()
                .when(self.collapsed, |row| row.justify_center())
                .px_1()
                .py_1()
                .rounded(px(theme::RADIUS_SM))
                .cursor_pointer()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(if self.view == ViewId::Settings {
                    pal.accent
                } else {
                    pal.fg_dim
                })
                .hover(|row| row.bg(pal.bg_hover).text_color(pal.fg))
                .child(IconName::Settings)
                .when(!self.collapsed, |row| row.child("设置"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.view = ViewId::Settings;
                    this.drawer_open = false;
                    cx.notify();
                })),
        )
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
        ViewId::Settings => IconName::Settings,
    }
}
