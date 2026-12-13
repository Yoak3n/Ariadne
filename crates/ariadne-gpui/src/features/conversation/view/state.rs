//! 会话视图的状态与生命周期：切课 / 载入会话树 / 轮末聚焦 / 占位卡落点。
//!
//! 发送一轮与事件轮询在 `turn.rs`，动作在 `actions.rs`，这一帧的界面在 `render.rs`。
//! 字段是 `pub`：同一视图的兄弟子模块（渲染 / 动作 / 交互件）要直接读写。

use std::collections::HashSet;

use ariadne_pipeline::chat::reference::ReferenceBlock;
use ariadne_pipeline::chat::tree::SessionNode;
use ariadne_pipeline::db::DomainRow;
use gpui::{AppContext, Context, Entity, Point, ScrollHandle, Subscription, Window};
use gpui_kit::component::input::{InputEvent, InputState};

use crate::course_map::Position;
use crate::features::conversation::detail::TurnDetail;
use crate::features::conversation::detail_selection::ReferenceSelected;
use crate::features::conversation::layout::Layout;
use crate::features::conversation::live::LiveTurn;
use crate::features::conversation::queue::TurnQueue;
use crate::pan::PanState;

/// 可发言的支线（未折叠）。
pub struct OpenBranch {
    pub id: String,
    pub label: String,
}

pub struct ConversationView {
    pub domain: Option<DomainRow>,
    pub tree: Option<SessionNode>,
    pub layout: Layout,
    /// 当前学习位置 + 轮号→所属章（会话头部与画布分隔线用）。
    pub position: Position,
    pub error: Option<String>,
    pub loading: bool,
    pub input: Entity<InputState>,
    /// 输入框上方的引用块（选段 / 文件 / URL）；发送后清空。
    pub references: Vec<ReferenceBlock>,
    /// 「+ 引用」面板开着。
    pub reference_menu_open: bool,
    /// 引用面板的错误（路径为空 / URL 不合法）。
    pub reference_error: Option<String>,
    pub file_path_input: Entity<InputState>,
    pub file_lines_input: Entity<InputState>,
    pub url_input: Entity<InputState>,
    /// 生成中打下的下一条（按支线捕获）。
    pub queue: TurnQueue,
    /// 本轮停止通道；`None` = 还没拿到（启动瞬间）。
    pub cancel: Option<tokio::sync::watch::Sender<bool>>,
    /// 用户已经点过停止、通道还没到：到了立刻置 true。
    pub stop_requested: bool,
    pub branches: Vec<OpenBranch>,
    /// 点开过的折叠支线 id：布局据此把它们的轮卡展开在摘要卡下面。
    pub expanded_folds: HashSet<String>,
    /// 选中的支线；`None` = 发送时自动开新支线（label 取消息前缀）。
    pub selected_branch: Option<String>,
    pub busy: bool,
    /// 生成中的实时状态（正文 / 活动 / 阶段）：画布占位卡与右栏实时面共用。
    pub live: LiveTurn,
    /// 生成期间用户在翻看别的卡片：右栏不跟实时输出，轮末也不抢选中。
    pub reviewing: bool,
    /// 正在**原地重试**的那张主干轮卡：画布把失败卡就地显示成生成中，不另放占位卡。
    pub retrying: Option<String>,
    /// 右栏实时面的滚动句柄（跟随最新一段）。
    pub live_scroll: ScrollHandle,
    /// 切回实时后还要强制贴底几帧（新挂上的滚动范围第一帧量不到）。
    pub live_follow_frames: u8,
    /// 还在贴底跟随（用户往上翻看时置 false，不抢他的位置）。
    pub live_stuck: bool,
    /// 上一帧实时内容的长度（长了就贴底；没长则不动）。
    pub live_seen_len: usize,
    /// 轮末要聚焦的新卡 id（`{branch}#t{turn}`）；用户在翻看别的卡时留空。
    pub focus_turn: Option<String>,
    /// 动作失败（已是最后一节 / 缺分章规格 / 开支线被拒）：内联一条，不顶掉整个视图。
    pub notice: Option<String>,
    /// 本轮审批表（事件先来一张，危险命令再逐条推送）。
    pub broker: Option<std::sync::Arc<ariadne_pipeline::run::approval::ApprovalBroker>>,
    pub pending_approval: Option<ariadne_pipeline::run::approval::ApprovalPrompt>,
    /// 点开过程明细的轮。
    pub selected_turn: Option<String>,
    /// 右栏：选中这一轮的全文与过程（**常驻**，不是可关闭的抽屉）。
    pub detail: Entity<TurnDetail>,
    /// 右栏选段 → 引用块的订阅保活。
    _detail_sub: Subscription,
    /// 右栏占会话视图的宽度比例（可拖分隔条，与 web 版分栏同一手感）。
    pub pane_ratio: f32,
    /// 鼠标正停在的轮卡（悬停才露出「分支」）。
    pub hovered_card: Option<String>,
    /// 画布位移（拖动平移的当前偏移；横竖都不受限）。
    pub pan: Point<gpui::Pixels>,
    /// 画布缩放（滚轮，锚在光标下的点）。
    pub zoom: f32,
    /// 只用来取画布在窗口里的位置（缩放锚点的换算），不承载滚动。
    pub viewport: ScrollHandle,
    /// 正在拖动平移；`None` = 没按住。
    pub pan_drag: Option<PanState>,
    /// 本次按住期间已经拖动过：抑制松手时误触发的卡片点击。
    pub drag_moved: bool,
    /// 用户自己动过视野（拖过 / 缩过）：不再自动适配，别跟他抢。
    pub user_moved: bool,
    /// 下次渲染时按内容包围盒适配（首帧量不到视口，等布局出来再算）。
    pub fit_pending: bool,
    /// 等视口尺寸的渲染次数（量不到就放弃，不无限请求帧）。
    pub fit_retry: u8,
    /// 上一帧生成中占位卡的位置（出现 / 换格 / 消失都要重新适配画布）。
    pub last_spot: Option<(i32, u32)>,
}

impl ConversationView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("在这条支线里问……"));
        let file_path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("课程文件路径，如 src/main.rs"));
        let file_lines_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("行区间 10-20（可空）"));
        let url_input = cx.new(|cx| InputState::new(window, cx).placeholder("https://…"));
        let detail = cx.new(|_| TurnDetail::new());
        let detail_sub = cx.subscribe(&detail, |this, _, ev: &ReferenceSelected, cx| {
            this.references.push(ev.block.clone());
            cx.notify();
        });
        let this = Self {
            domain: None,
            tree: None,
            layout: Layout::default(),
            position: Position::default(),
            error: None,
            loading: true,
            input,
            references: Vec::new(),
            reference_menu_open: false,
            reference_error: None,
            file_path_input,
            file_lines_input,
            url_input,
            queue: TurnQueue::default(),
            cancel: None,
            stop_requested: false,
            branches: Vec::new(),
            expanded_folds: HashSet::new(),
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
            _detail_sub: detail_sub,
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
        };
        // Enter 发送（单行输入，Shift+Enter 也当发送；没有换行语义）。
        cx.subscribe_in(
            &this.input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.send(window, cx);
                }
            },
        )
        .detach();
        this
    }

    /// 画布上有没有任何一轮（空会话 = 还没开始学）。
    ///
    /// 入口按钮的**文案与动作共用这一个判据**：没轮次 → 「开始第一节课」并讲当前位置，
    /// 有轮次 → 「下一节」并往后推进。两边各判各的，就会出现「开始第一节课」却从
    /// 第二章开讲（生成期 `path_state` 已落在第一章，Next 会从它往后挪一格）。
    pub fn has_turns(&self) -> bool {
        // 折叠支线的轮卡会从画布收起来，但会话仍然「已经开始」，入口文案不能倒回第一节课。
        self.layout.total_turns > 0
    }

    /// 壳切课：换领域、清画布与在途轮状态，重载会话树。`None` = 库里还没有课程。
    pub fn set_domain(&mut self, domain: Option<DomainRow>, cx: &mut Context<Self>) {
        let domain_id = domain.as_ref().map(|item| item.id.clone());
        self.domain = domain;
        self.tree = None;
        self.layout = Layout::default();
        self.position = Position::default();
        self.branches.clear();
        self.expanded_folds.clear();
        self.selected_branch = None;
        self.references.clear();
        self.reference_menu_open = false;
        self.reference_error = None;
        self.queue = TurnQueue::default();
        self.cancel = None;
        self.stop_requested = false;
        self.selected_turn = None;
        self.detail.update(cx, |detail, cx| {
            detail.clear(cx);
            detail.set_domain(domain_id, cx);
        });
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
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// 点卡：右栏（常驻阅读面）切到这一轮；再点同一张不收起——右栏本来就不该关。
    ///
    /// 发送目标跟着点的那张卡走（web 版「下一轮说在哪儿」同口径）：
    /// 支线卡 → 那条支线；主干卡 → 主干（发送时自动从末尾开新支线）。
    pub fn on_pick(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        // 拖动平移后的松手不算点击：否则拖一下画布就把卡片选中了。
        if self.drag_moved {
            return;
        }
        // 右栏已经在读这一轮：再点同一张卡只当「点过了」，不重新载入——
        // 重载会把正文滚回顶部、收起过程明细，等于把用户刚翻到的位置拿走。
        // （生成中且右栏在读实时面时不在此列：点卡是切回这一轮的内容。）
        if !self.following_live() && self.selected_turn.as_deref() == Some(node.id.as_str()) {
            return;
        }
        // 生成中翻看别的卡：右栏改读这一张，生成在后台继续（「回到实时」可回来）。
        if self.busy {
            self.reviewing = true;
        }
        self.focus_node(node, cx);
    }

    /// 把选中与右栏切到某一轮（发送目标跟着走）。
    pub fn ghost_clicked(&mut self, cx: &mut Context<Self>) {
        if self.drag_moved {
            return;
        }
        self.follow_live(cx);
    }

    /// 切回实时输出：右栏重新跟着正在跑的那一轮，并强制贴底一次。
    pub fn follow_live(&mut self, cx: &mut Context<Self>) {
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
