//! 会话树载入后的投影与阅读位置（从 `state.rs` 拆出）：apply / 详情刷新 / 聚焦。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};
use gpui::Context;

use ariadne_pipeline::db::DomainRow;

use crate::features::conversation::card_meta;
use crate::features::conversation::layout;
use crate::features::conversation::pending_spot;
use crate::features::conversation::pending_spot::PendingSpot;
use crate::features::conversation::view::state::OpenBranch;
use crate::features::conversation::ConversationView;
use crate::store;

impl ConversationView {
    pub fn focus_node(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        self.selected_branch = if node.branch == TRUNK_ID {
            None
        } else {
            Some(node.branch.clone())
        };
        self.selected_turn = Some(node.id.clone());
        self.detail.update(cx, |detail, cx| detail.load(node, cx));
        cx.notify();
    }

    /// 启动一次后台载入（切课与每轮结束后共用）。
    pub fn spawn_load(&mut self, domain: DomainRow, cx: &mut Context<Self>) {
        let expected = domain.id.clone();
        let load = cx
            .background_executor()
            .spawn(async move { store::load_conversation(domain) });
        cx.spawn(async move |this, cx| {
            let loaded = load.await;
            let _ = this.update(cx, |this, cx| {
                // 载入期间又切了课：旧课程的树不能盖回来
                if this.domain.as_ref().map(|d| d.id.as_str()) != Some(expected.as_str()) {
                    return;
                }
                this.apply(loaded, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// 轮末重载（课程不变，静默刷新）。
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(domain) = self.domain.clone() {
            self.spawn_load(domain, cx);
        }
    }

    fn apply(&mut self, loaded: store::ConversationLoad, cx: &mut Context<Self>) {
        self.loading = false;
        self.domain = Some(loaded.domain);
        self.position = loaded.position;
        match loaded.tree {
            Ok(tree) => {
                self.branches = open_branches(&tree);
                if let Some(sel) = &self.selected_branch {
                    if !self.branches.iter().any(|b| &b.id == sel) {
                        self.selected_branch = None;
                    }
                }
                self.tree = Some(tree);
                // 载入时可能正有一轮在生成（先开再问）：布局把它的占位格一起排进去。
                self.refresh_layout();
                self.error = None;
                // 结构变了：没被用户动过视野就重新适配（web `fitIfAuto` 同口径）。
                self.fit_pending = true;
                self.fit_retry = 0;
            }
            Err(e) => {
                self.tree = None;
                self.layout = Default::default();
                self.error = Some(e);
            }
        }
        // 树重载后右栏跟着更新：同一轮补全的正文刷新、被删的轮清空
        // （常驻面板不能停在一份过期快照上）。
        self.refresh_detail(cx);
        // 轮末聚焦刚落库的那张新卡（id 由后端带回来的轮号拼）；
        // 用户翻过别的卡时 `focus_turn` 是空的，选中不动。
        if let Some(id) = self.focus_turn.take() {
            let landed = self
                .tree
                .as_ref()
                .and_then(|tree| card_meta::find_turn(tree, &id))
                .cloned();
            match landed {
                Some(node) => self.focus_node(node, cx),
                // 白跑一轮（没落卡）：退回最新一轮，别把右栏留在旧位置。
                None => self.focus_last_turn(cx),
            }
        } else if self.selected_turn.is_none() {
            // 首屏没有选中时直接读最新一轮（右栏常驻，
            // 不该一进来就是空白——与 web 版默认读主干末轮同一口径）。
            self.focus_last_turn(cx);
        }
        // 本轮结束刷新完树，排队里的下一条自己发出去。
        self.flush_queue(cx);
    }

    /// 按重载后的树刷新右栏：选中的轮还在就静默更新内容，不在就清空。
    fn refresh_detail(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_turn.clone() else {
            return;
        };
        let node = self
            .tree
            .as_ref()
            .and_then(|tree| card_meta::find_turn(tree, &id))
            .cloned();
        match node {
            Some(node) => self
                .detail
                .update(cx, |detail, cx| detail.refresh(node, cx)),
            None => {
                self.selected_turn = None;
                self.detail.update(cx, |detail, cx| detail.clear(cx));
            }
        }
    }

    /// 把阅读位置落到最新一条主干轮（主线开讲后与 web 版一致：右栏直接读新卡）。
    fn focus_last_turn(&mut self, cx: &mut Context<Self>) {
        let Some(node) = self
            .tree
            .as_ref()
            .and_then(card_meta::last_trunk_turn)
            .cloned()
        else {
            return;
        };
        self.focus_node(node, cx);
    }

    pub fn select_branch(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.selected_branch = id;
        cx.notify();
    }

    /// 生成中是否跟着实时输出（右栏读实时面；画布不把某张卡显示成选中）。
    pub fn following_live(&self) -> bool {
        self.busy && !self.reviewing
    }

    /// 生成中占位卡的落点；原地重试时不放占位卡（那一格就是失败卡自己）。
    pub fn pending_spot(&self) -> Option<PendingSpot> {
        if !self.busy || self.retrying.is_some() {
            return None;
        }
        let tree = self.tree.as_ref()?;
        pending_spot::pending_spot(tree, &self.layout, self.live.branch.as_deref())
    }

    /// 生成中的那一轮落在哪条链：布局要给它的那一格提前占位。
    /// 原地重试不新占格（失败卡就地变生成中）。
    fn pending_layout_spec(&self) -> Option<layout::Pending<'_>> {
        if !self.busy || self.retrying.is_some() {
            return None;
        }
        Some(match self.live.branch.as_deref() {
            Some(branch) => layout::Pending::Branch(branch),
            None => layout::Pending::Trunk,
        })
    }

    /// 树或生成状态变了就重算布局：新卡/占位卡一出现，整张画布自动重新收紧。
    pub fn refresh_layout(&mut self) {
        let next = match self.tree.as_ref() {
            Some(tree) => layout::conversation_layout(
                tree,
                layout::LayoutOptions {
                    pending: self.pending_layout_spec(),
                    expanded: self.expanded_folds.clone(),
                },
            ),
            None => layout::Layout::default(),
        };
        self.layout = next;
    }

    /// 点折叠摘要卡：展开 / 收起这条支线的轮卡，并重排画布。
    pub fn toggle_fold(&mut self, branch: String, cx: &mut Context<Self>) {
        if !self.expanded_folds.remove(&branch) {
            self.expanded_folds.insert(branch);
        }
        self.refresh_layout();
        // 展开会往下长出新的行：没被用户拖过视野就重新适配一次。
        self.fit_pending = true;
        self.fit_retry = 0;
        cx.notify();
    }
}

fn open_branches(node: &SessionNode) -> Vec<OpenBranch> {
    let mut out = Vec::new();
    for child in &node.children {
        match child.kind {
            NodeKind::Branch => {
                if child.closed.is_none() {
                    out.push(OpenBranch {
                        id: child.id.clone(),
                        // 名字取第一条用户消息（支线不命名，身份就是内容）。
                        label: card_meta::branch_label(child),
                    });
                }
                out.extend(open_branches(child));
            }
            NodeKind::Turn => out.extend(open_branches(child)),
        }
    }
    out
}
