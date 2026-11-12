//! 会话视图的状态与生命周期：切课 / 载入会话树 / 轮末聚焦 / 占位卡落点。
//!
//! 发送一轮与事件轮询在 `turn.rs`，动作在 `actions.rs`，这一帧的界面在 `render.rs`。
//! 字段是 `pub(super)`：同一视图的兄弟子模块（渲染 / 动作 / 交互件）要直接读写。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};
use ariadne_pipeline::db::DomainRow;
use gpui::{AppContext, Context, Entity, Point, ScrollHandle, Window};
use gpui_kit::component::input::InputState;

use crate::course_map::Position;
use crate::features::conversation::card_meta;
use crate::features::conversation::detail::TurnDetail;
use crate::features::conversation::layout::{self, Layout};
use crate::features::conversation::live::LiveTurn;
use crate::features::conversation::pending_spot::{self, PendingSpot};
use crate::pan::PanState;
use crate::store;

/// 可发言的支线（未折叠）。
pub(super) struct OpenBranch {
    pub(super) id: String,
    pub(super) label: String,
}

pub(crate) struct ConversationView {
    pub(super) domain: Option<DomainRow>,
    pub(super) tree: Option<SessionNode>,
    pub(super) layout: Layout,
    /// 当前学习位置 + 轮号→所属章（会话头部与画布分隔线用）。
    pub(super) position: Position,
    pub(super) error: Option<String>,
    pub(super) loading: bool,
    pub(super) input: Entity<InputState>,
    pub(super) branches: Vec<OpenBranch>,
    /// 选中的支线；`None` = 发送时自动开新支线（label 取消息前缀）。
    pub(super) selected_branch: Option<String>,
    pub(super) busy: bool,
    /// 生成中的实时状态（正文 / 活动 / 阶段）：画布占位卡与右栏实时面共用。
    pub(super) live: LiveTurn,
    /// 生成期间用户在翻看别的卡片：右栏不跟实时输出，轮末也不抢选中。
    pub(super) reviewing: bool,
    /// 正在**原地重试**的那张主干轮卡：画布把失败卡就地显示成生成中，不另放占位卡。
    pub(super) retrying: Option<String>,
    /// 右栏实时面的滚动句柄（跟随最新一段）。
    pub(super) live_scroll: ScrollHandle,
    /// 切回实时后还要强制贴底几帧（新挂上的滚动范围第一帧量不到）。
    pub(super) live_follow_frames: u8,
    /// 还在贴底跟随（用户往上翻看时置 false，不抢他的位置）。
    pub(super) live_stuck: bool,
    /// 上一帧实时内容的长度（长了就贴底；没长则不动）。
    pub(super) live_seen_len: usize,
    /// 轮末要聚焦的新卡 id（`{branch}#t{turn}`）；用户在翻看别的卡时留空。
    pub(super) focus_turn: Option<String>,
    /// 动作失败（已是最后一节 / 缺分章规格 / 开支线被拒）：内联一条，不顶掉整个视图。
    pub(super) notice: Option<String>,
    /// 本轮审批表（事件先来一张，危险命令再逐条推送）。
    pub(super) broker: Option<std::sync::Arc<ariadne_pipeline::run::approval::ApprovalBroker>>,
    pub(super) pending_approval: Option<ariadne_pipeline::run::approval::ApprovalPrompt>,
    /// 点开过程明细的轮。
    pub(super) selected_turn: Option<String>,
    /// 右栏：选中这一轮的全文与过程（**常驻**，不是可关闭的抽屉）。
    pub(super) detail: Entity<TurnDetail>,
    /// 右栏占会话视图的宽度比例（可拖分隔条，与 web 版分栏同一手感）。
    pub(super) pane_ratio: f32,
    /// 鼠标正停在的轮卡（悬停才露出「分支」）。
    pub(super) hovered_card: Option<String>,
    /// 画布位移（拖动平移的当前偏移；横竖都不受限）。
    pub(super) pan: Point<gpui::Pixels>,
    /// 画布缩放（滚轮，锚在光标下的点）。
    pub(super) zoom: f32,
    /// 只用来取画布在窗口里的位置（缩放锚点的换算），不承载滚动。
    pub(super) viewport: ScrollHandle,
    /// 正在拖动平移；`None` = 没按住。
    pub(super) pan_drag: Option<PanState>,
    /// 本次按住期间已经拖动过：抑制松手时误触发的卡片点击。
    pub(super) drag_moved: bool,
    /// 用户自己动过视野（拖过 / 缩过）：不再自动适配，别跟他抢。
    pub(super) user_moved: bool,
    /// 下次渲染时按内容包围盒适配（首帧量不到视口，等布局出来再算）。
    pub(super) fit_pending: bool,
    /// 等视口尺寸的渲染次数（量不到就放弃，不无限请求帧）。
    pub(super) fit_retry: u8,
    /// 上一帧生成中占位卡的位置（出现 / 换格 / 消失都要重新适配画布）。
    pub(super) last_spot: Option<(i32, u32)>,
}

impl ConversationView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("在这条支线里问……"));
        let detail = cx.new(|_| TurnDetail::new());
        Self {
            domain: None,
            tree: None,
            layout: Layout::default(),
            position: Position::default(),
            error: None,
            loading: true,
            input,
            branches: Vec::new(),
            selected_branch: None,
            busy: false,
            live: LiveTurn::default(),
            reviewing: false,
            retrying: None,
            live_scroll: ScrollHandle::new(),
            live_follow_frames: 0,
            live_stuck: true,
            live_seen_len: 0,
            focus_turn: None,
            notice: None,
            broker: None,
            pending_approval: None,
            selected_turn: None,
            detail,
            pane_ratio: 0.42,
            hovered_card: None,
            pan: Point::default(),
            zoom: 1.0,
            viewport: ScrollHandle::new(),
            pan_drag: None,
            drag_moved: false,
            user_moved: false,
            fit_pending: true,
            fit_retry: 0,
            last_spot: None,
        }
    }

    /// 画布上有没有任何一轮（空会话 = 还没开始学）。
    ///
    /// 入口按钮的**文案与动作共用这一个判据**：没轮次 → 「开始第一节课」并讲当前位置，
    /// 有轮次 → 「下一节」并往后推进。两边各判各的，就会出现「开始第一节课」却从
    /// 第二章开讲（生成期 `path_state` 已落在第一章，Next 会从它往后挪一格）。
    pub(super) fn has_turns(&self) -> bool {
        !self.layout.turns.is_empty()
    }

    /// 壳切课：换领域、清画布与在途轮状态，重载会话树。`None` = 库里还没有课程。
    pub(crate) fn set_domain(&mut self, domain: Option<DomainRow>, cx: &mut Context<Self>) {
        self.domain = domain;
        self.tree = None;
        self.layout = Layout::default();
        self.position = Position::default();
        self.branches.clear();
        self.selected_branch = None;
        self.selected_turn = None;
        self.detail.update(cx, |detail, cx| detail.clear(cx));
        self.hovered_card = None;
        self.pan = Point::default();
        self.zoom = 1.0;
        self.pan_drag = None;
        self.drag_moved = false;
        self.user_moved = false;
        self.fit_pending = true;
        self.fit_retry = 0;
        self.last_spot = None;
        self.busy = false;
        self.live = LiveTurn::default();
        self.reviewing = false;
        self.retrying = None;
        self.live_follow_frames = 0;
        self.live_stuck = true;
        self.live_seen_len = 0;
        self.focus_turn = None;
        self.notice = None;
        self.broker = None;
        self.pending_approval = None;
        match self.domain.clone() {
            Some(domain) => {
                self.loading = true;
                self.error = None;
                self.spawn_load(domain, cx);
            }
            None => {
                self.loading = false;
                self.error = Some("库中还没有任何课程".into());
            }
        }
        cx.notify();
    }

    /// 有一轮在跑（删课程前由壳询问，避免删掉正在写的会话）。
    pub(crate) fn busy(&self) -> bool {
        self.busy
    }

    /// 点卡：右栏（常驻阅读面）切到这一轮；再点同一张不收起——右栏本来就不该关。
    ///
    /// 发送目标跟着点的那张卡走（web 版「下一轮说在哪儿」同口径）：
    /// 支线卡 → 那条支线；主干卡 → 主干（发送时自动从末尾开新支线）。
    pub(crate) fn on_pick(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        // 拖动平移后的松手不算点击：否则拖一下画布就把卡片选中了。
        if self.drag_moved {
            return;
        }
        // 生成中翻看别的卡：右栏改读这一张，生成在后台继续（「回到实时」可回来）。
        if self.busy {
            self.reviewing = true;
        }
        self.focus_node(node, cx);
    }

    /// 把选中与右栏切到某一轮（发送目标跟着走）。
    fn focus_node(&mut self, node: SessionNode, cx: &mut Context<Self>) {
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
    fn spawn_load(&mut self, domain: DomainRow, cx: &mut Context<Self>) {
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
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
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
                self.layout = layout::conversation_layout(&tree);
                self.branches = open_branches(&tree);
                if let Some(sel) = &self.selected_branch {
                    if !self.branches.iter().any(|b| &b.id == sel) {
                        self.selected_branch = None;
                    }
                }
                self.tree = Some(tree);
                self.error = None;
                // 结构变了：没被用户动过视野就重新适配（web `fitIfAuto` 同口径）。
                self.fit_pending = true;
                self.fit_retry = 0;
            }
            Err(e) => {
                self.tree = None;
                self.layout = Layout::default();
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

    pub(super) fn select_branch(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.selected_branch = id;
        cx.notify();
    }

    /// 生成中是否跟着实时输出（右栏读实时面；画布不把某张卡显示成选中）。
    pub(super) fn following_live(&self) -> bool {
        self.busy && !self.reviewing
    }

    /// 生成中占位卡的落点；原地重试时不放占位卡（那一格就是失败卡自己）。
    pub(super) fn pending_spot(&self) -> Option<PendingSpot> {
        if !self.busy || self.retrying.is_some() {
            return None;
        }
        let tree = self.tree.as_ref()?;
        Some(pending_spot::pending_spot(
            tree,
            &self.layout,
            self.live.branch.as_deref(),
        ))
    }

    /// 点画布上的生成中占位卡：回到实时输出（拖动后面的松手不算点击）。
    pub(crate) fn ghost_clicked(&mut self, cx: &mut Context<Self>) {
        if self.drag_moved {
            return;
        }
        self.follow_live(cx);
    }

    /// 切回实时输出：右栏重新跟着正在跑的那一轮，并强制贴底一次。
    pub(crate) fn follow_live(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            return;
        }
        self.reviewing = false;
        self.selected_turn = None;
        // 新挂上的实时面第一帧量不到滚动范围：多贴几帧底。
        self.live_follow_frames = 2;
        self.live_stuck = true;
        cx.notify();
    }
}

/// 收集未折叠的支线（树序）。
///
/// 支线一般挂在**某一轮**下面（投影把分叉点定位到轮上），所以 Turn 也要往下走——
/// 只顺着 Branch 递归会漏掉绝大多数支线，底部选择器里就只剩空会话时岔出的那几条。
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
