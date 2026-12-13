//! 线③ 视图：起跑检查 + 检查历史。事实源 = `check-<slug>.jsonl`（append-only）；
//! 一条记录一卡：概念 + 判定档位 + 缺/错清单 + 建议。

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use ariadne_pipeline::check::{CheckLog, CheckReport};
use ariadne_pipeline::db::DomainRow;
use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Entity, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use crate::features::check::actions::{self, CheckEvent};
use crate::features::conversation::snippet;
use crate::{store, theme};

/// 可选目标：节点行 id + 原名。
struct NodeOption {
    id: String,
    label: String,
}

pub struct CheckView {
    domain: Option<DomainRow>,
    nodes: Vec<NodeOption>,
    selected_node: Option<String>,
    input: Entity<InputState>,
    running: bool,
    last_report: Option<CheckReport>,
    history: Vec<CheckLog>,
    error: Option<String>,
    loading: bool,
}

impl CheckView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("用自己的话讲一遍这个概念……"));
        Self {
            domain: None,
            nodes: Vec::new(),
            selected_node: None,
            input,
            running: false,
            last_report: None,
            history: Vec::new(),
            error: None,
            loading: true,
        }
    }

    /// 壳切课：换领域、清选中与上次判定，重读节点与历史。`None` = 库里还没有课程。
    pub fn set_domain(&mut self, domain: Option<DomainRow>, cx: &mut Context<Self>) {
        self.domain = domain;
        self.nodes.clear();
        self.selected_node = None;
        self.last_report = None;
        self.history.clear();
        self.running = false;
        self.error = None;
        match self.domain.clone() {
            Some(_) => self.spawn_load(cx),
            None => {
                self.loading = false;
                self.error = Some("库中还没有任何课程".into());
            }
        }
        cx.notify();
    }

    /// 其他视图改了学习状态后重读节点与历史（保留当前选中的节）。
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.spawn_load(cx);
    }

    /// 起一次后台载入（切课 / 刷新 / 每次检查结束后共用）。
    fn spawn_load(&mut self, cx: &mut Context<Self>) {
        let Some(domain) = self.domain.clone() else {
            return;
        };
        let expected = domain.id.clone();
        self.loading = true;
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            let history = store::check_history(&db_path, &domain.name);
            let snap = store::snapshot(&db_path, &domain.id);
            let nodes = snap
                .as_ref()
                .map(|_| s_nodes(&db_path, &domain.id))
                .unwrap_or_default();
            let current = snap.ok().and_then(|s| s.current_node_id);
            (history, nodes, current)
        });
        cx.spawn(async move |this, cx| {
            let (history, nodes, current) = task.await;
            let _ = this.update(cx, |this, cx| {
                // 载入期间又切了课：旧课程的节点/历史不能盖回来
                if this.domain.as_ref().map(|d| d.id.as_str()) != Some(expected.as_str()) {
                    return;
                }
                this.loading = false;
                this.history = history;
                this.nodes = nodes
                    .into_iter()
                    .map(|n| NodeOption {
                        id: n.0,
                        label: n.1,
                    })
                    .collect();
                this.selected_node = this
                    .selected_node
                    .clone()
                    .or(current)
                    .or(this.nodes.first().map(|n| n.id.clone()));
                cx.notify();
            });
        })
        .detach();
    }

    /// 有一次检查在跑（删课程前由壳询问）。
    pub fn busy(&self) -> bool {
        self.running
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let Some(domain) = self.domain.as_ref().map(|d| d.name.clone()) else {
            return;
        };
        let Some(node) = self.selected_node.clone() else {
            return;
        };
        let explanation = self.input.read(cx).value().trim().to_string();
        if explanation.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        actions::run_check(&domain, &node, &explanation, tx);
        self.running = true;
        self.input =
            cx.new(|cx| InputState::new(window, cx).placeholder("用自己的话讲一遍这个概念……"));
        self.start_poll(rx, domain, cx);
        cx.notify();
    }

    /// `running_domain` 是发起时的课程：切课后旧检查的判定不落到新课程上。
    fn start_poll(
        &mut self,
        rx: Receiver<CheckEvent>,
        running_domain: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| loop {
            let stale = this
                .read_with(cx, |this, _| {
                    this.domain.as_ref().map(|d| d.name.as_str()) != Some(running_domain.as_str())
                })
                .unwrap_or(true);
            if stale {
                break;
            }
            match rx.try_recv() {
                Ok(CheckEvent::Done(result)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.running = false;
                        match result {
                            Ok(report) => this.last_report = Some(report),
                            Err(e) => this.error = Some(e),
                        }
                        // 判定已落库：重载自己的历史；壳再刷新地图 / 资料。
                        this.spawn_load(cx);
                        cx.emit(crate::features::check::CheckFinished);
                        cx.notify();
                    });
                    break;
                }
                Err(TryRecvError::Empty) => {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                }
                Err(TryRecvError::Disconnected) => break,
            }
        })
        .detach();
    }

    /// 起跑区：目标节点 chips + 复述输入 + 起跑。
    fn composer(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();
        let chips: Vec<gpui::AnyElement> = self
            .nodes
            .iter()
            .map(|n| {
                let id = n.id.clone();
                let selected = self.selected_node.as_deref() == Some(n.id.as_str());
                div()
                    .id(gpui::ElementId::Name(format!("node-{}", n.id).into()))
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .text_size(theme::fs(theme::FS_XS))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(pal.accent).text_color(pal.bg))
                    .when(!selected, |d| {
                        d.bg(pal.bg_soft)
                            .text_color(pal.fg_dim)
                            .border_1()
                            .border_color(t.border)
                    })
                    .child(snippet(&n.label, 12))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.selected_node = Some(id.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        h_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .flex_wrap()
            .children(chips)
            .child(Input::new(&self.input).flex_1().min_w(px(200.)))
            .child(
                Button::new("run-check")
                    .label("检查")
                    .loading(self.running)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.start(window, cx);
                    })),
            )
            .into_any_element()
    }

    /// 最新判定条（本轮结果的即时反馈；历史卡随后跟上）。
    fn last_report_line(&self, pal: &theme::Palette) -> gpui::AnyElement {
        match &self.last_report {
            Some(r) => v_flex()
                .mx_3()
                .my_1()
                .p_2()
                .gap_1()
                .rounded(px(theme::RADIUS_MD))
                .bg(pal.bg_raised)
                .border_1()
                .border_color(verdict_color(&r.verdict, pal))
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_MD))
                        .text_color(verdict_color(&r.verdict, pal))
                        .child(format!("{} · {}", r.verdict, r.reply)),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_dim)
                        .child(format!(
                            "新待补 {} · 跳过重复 {} · 信号 {} · 推进 {}",
                            r.pending_created, r.pending_duplicate, r.signals, r.advanced
                        )),
                )
                .into_any_element(),
            None => gpui::Empty.into_any_element(),
        }
    }
}

/// 节点表（id, 原名），按深度与标签序（快照默认序）。
fn s_nodes(db_path: &std::path::Path, domain_id: &str) -> Vec<(String, String)> {
    store::snapshot(db_path, domain_id)
        .map(|s| {
            s.nodes
                .iter()
                .map(|n| (n.id.clone(), n.label.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// 判定档位 → 呈现色。未知档位走灰。
fn verdict_color(verdict: &str, pal: &theme::Palette) -> gpui::Hsla {
    match verdict {
        "讲清了" => pal.ok,
        "差一点" => pal.warning,
        "没讲清" => pal.error,
        _ => pal.fg_dim,
    }
}

impl Render for CheckView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        if self.loading && self.history.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取检查历史中…")
                .into_any_element();
        }
        if let Some(err) = self.error.clone() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child(err)
                .into_any_element();
        }

        let cards: Vec<gpui::AnyElement> = self
            .history
            .iter()
            .rev()
            .map(|c| {
                v_flex()
                    .mx_3()
                    .my_2()
                    .p_3()
                    .gap_1()
                    .rounded(px(theme::RADIUS_MD))
                    .bg(pal.bg_soft)
                    .border_1()
                    .border_color(pal.line)
                    .child(
                        // 概念 + 档位 + 时间一行
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(theme::fs(theme::FS_LG))
                                    .text_color(pal.fg)
                                    .child(c.node.clone()),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(px(theme::RADIUS_SM))
                                    .bg(pal.bg_raised)
                                    .text_size(theme::fs(theme::FS_XS))
                                    .text_color(verdict_color(&c.verdict, &pal))
                                    .child(c.verdict.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(theme::fs(theme::FS_XS))
                                    .text_color(pal.fg_faint)
                                    .child(c.created_at.clone()),
                            ),
                    )
                    .when(!c.covered.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_SM))
                                .text_color(pal.ok)
                                .child(format!("讲到了：{}", c.covered.join("、"))),
                        )
                    })
                    .children(c.missing.iter().map(|m| {
                        div()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.warning)
                            .child(format!("缺 {}：{}", m.node, m.why))
                    }))
                    .children(c.wrong.iter().map(|w| {
                        div()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.error)
                            .child(format!("错 {} → {}", w.point, w.fix))
                    }))
                    .when_some(c.advice.clone(), |d, advice| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_SM))
                                .text_color(pal.fg_dim)
                                .child(advice),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        // cards 已物化（借用结束），composer 才能可变借 self。

        v_flex()
            .size_full()
            .child(self.composer(cx))
            .child(self.last_report_line(&pal))
            .child(
                div()
                    .id("check-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .id("check-refresh")
                            .px_3()
                            .py_2()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.accent)
                            .cursor_pointer()
                            .child("↻ 刷新")
                            .on_click(cx.listener(|this, _, _, cx| this.spawn_load(cx))),
                    )
                    .when(self.history.is_empty(), |d| {
                        d.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_color(pal.fg_dim)
                                .text_size(theme::fs(theme::FS_MD))
                                .child("还没有检查记录：挑一个概念，用自己的话讲一遍"),
                        )
                    })
                    .children(cards),
            )
            .into_any_element()
    }
}
