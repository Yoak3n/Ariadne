//! 会话树投影：事件 → **branch / turn 两种节点**（ADR-0008）。
//!
//! 事实源仍是 `chat-<领域>/session.jsonl`——这里**不新增表、不改写入路径**，
//! 只是把已有事件重新分组（决策 2）。分支骨架直接复用 cos 的
//! `branch_tree`，本模块只负责两件它不做的事：
//!
//! 1. **切轮**：某分支自己的 `turn/start` … `turn/end` 之间的事件即一轮（按 `seq` 区间归属，
//!    不靠消息上的字段——`user/message` 本身不带 turn 号）；
//! 2. **定位插点**：子分支挂在它**分叉的那一轮**下（决策 3）。判据是**地板规则**：
//!    `fork_seq` 落在哪一轮的起点之后，就挂那一轮；只有 `fork_seq == 0`（空会话就岔了）
//!    或落在**第一轮之前**才挂到分支节点下、排在第一轮之前。详见 [`project`] 里的注释——
//!    「最后一轮之后」不是边角情况，它正是「在当前位置末尾开一条支线」。
//!
//! 轮号只作内部键与排序依据（决策 5），不在 UI 上显示；卡片内容是「这一轮的对话本身」，
//! 不做摘要（决策 7、8）。
//!
//! **形状说明**：两种节点用**同一条结构 + `kind` 判别**，而不是判别联合。理由有二：
//! 前端递归结构只需一个 `children` 类型；以及 `pnpm check:types` 做的是字段级比对，
//! 判别联合的 tag 字段在 Rust 侧没有对应字段，会被判成漂移。

use std::collections::BTreeMap;

use cos::session::{branch_tree, BranchNode, SessionEvent, SessionEventData, TurnEndReason};
use serde::Serialize;

/// 步明细的收集（思考 + 工具调用，含截断）自成一格：切轮与插点不该关心它。
mod steps;

pub use steps::{StepCall, TurnStep};

/// 主干的节点 id（cos 用 `None` 表示主干，投影里统一成字符串，前端也用它）。
pub const TRUNK_ID: &str = "trunk";

/// 节点种类（决策 1：只有两种，交替出现，树深不限）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// 分支（主干也是其中一种）。
    Branch,
    /// 一轮对话。
    Turn,
}

/// 会话树节点（IPC 形状与投影结果同构，不再多一层 DTO）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionNode {
    /// 节点种类。
    pub kind: NodeKind,
    /// 节点自己的键：分支是分支 id（主干为 [`TRUNK_ID`]），轮是 `br_1#t5`。
    pub id: String,
    /// 所属分支 id（分支节点即自身；轮节点是它所在的支线）。
    pub branch: String,
    /// 人读标签（分支才有；轮节点为空串）。
    pub label: String,
    /// 分叉点（父分支 seq 空间；主干与轮节点为 0）。
    pub fork_seq: u64,
    /// 折叠摘要（未折叠为 `None`）。
    pub closed: Option<String>,
    /// 折叠之后又续上了（「已折叠」不等于「已完结」）。
    pub resumed: bool,
    /// 轮号（全局单调；支线里会跳号，只作排序与内部键，不显示）。
    pub turn: Option<u32>,
    /// 本轮起始 seq（`turn/start`）；分支节点为 `None`。
    pub seq_start: Option<u64>,
    /// 本轮最后一个事件的 seq（含；没有 `turn/end` 时就是轮内最后一个事件）。
    pub seq_end: Option<u64>,
    /// 本轮时长（毫秒：`turn/start` 事件时间 → 轮内最后一个事件时间）。
    ///
    /// 中断/崩溃的轮也算到最后一个事件（与 `seq_end` 同一口径）；
    /// 没有时间戳（旧日志）或时长为 0 时为 `None`。前端的「过程」折叠行据此报耗时。
    pub duration_ms: Option<u64>,
    /// 用户这一轮说的话（本轮第一条 user/message）。
    pub user: Option<String>,
    /// 模型回复（本轮各 step 的 assistant/message 正文，按序用空行拼接）。
    pub reply: Option<String>,
    /// 结束原因（`completed` / `aborted` / …）；没有 `turn/end` 则 `None`。
    pub end: Option<String>,
    /// 结束细节（`aborted` 的原因、`error` 的文本）。
    pub end_detail: Option<String>,
    /// 本轮的步明细：思考文本 + 工具调用与结果（只有有东西可折的步；分支节点为空）。
    ///
    /// 这是「中间那几轮」在界面上的折叠层——`reply` 只有正文，
    /// 思考与工具调用在这里（截断上限见 [`steps`]）。
    pub steps: Vec<TurnStep>,
    /// 子节点：分支节点下是「定位不到插点的子分支 + 本分支的轮」，
    /// 轮节点下是挂在它身上的子分支。
    pub children: Vec<SessionNode>,
}

impl SessionNode {
    /// 空节点的公共部分（其余字段由两种构造分别填）。
    fn new(kind: NodeKind, id: String, branch: String) -> Self {
        Self {
            kind,
            id,
            branch,
            label: String::new(),
            fork_seq: 0,
            closed: None,
            resumed: false,
            turn: None,
            seq_start: None,
            seq_end: None,
            duration_ms: None,
            user: None,
            reply: None,
            end: None,
            end_detail: None,
            steps: Vec::new(),
            children: Vec::new(),
        }
    }
}

/// 投影整棵树（返回根节点；调用方一般只关心它的 `children`）。
pub fn session_tree(events: &[SessionEvent]) -> SessionNode {
    project(&branch_tree(events), events)
}

/// 一条分支切出来的轮（对外形状见 [`SessionNode`]）。
struct RawTurn {
    turn: u32,
    seq_start: u64,
    seq_end: u64,
    duration_ms: Option<u64>,
    user: Option<String>,
    reply: String,
    end: Option<String>,
    end_detail: Option<String>,
    steps: Vec<TurnStep>,
}

/// 递归投影一条分支：先切它自己的轮，再把子分支插到对应位置。
fn project(node: &BranchNode, events: &[SessionEvent]) -> SessionNode {
    let turns = turns_of(events, node.id.as_deref());

    // 子分支按 fork_seq 找插点：**地板规则**——挂到「起点不晚于分叉点的最后一轮」下。
    //
    // 为什么不是「必须落在某一轮的 [start, end] 内」：`fork_seq` 缺省取会话最后一个事件的
    // seq（`chat/branch.rs::open_branch`），那常常是**上一条支线的开启事件**，不属于任何一轮。
    // 按老口径它匹配不上 → 被塞进「第一轮之前」→ 画布上比同级支线高出一整行（主干自身那行），
    // 看着像嵌套（2026-10-13 用户实报：两条都挂在主干下的支线，一条跑到另一条上面）。
    // 它真正的语义是「在当前位置末尾分叉」，该挂到它前面那一轮——地板规则正是这个意思，
    // 顺带把「两轮之间的空档」也归到前一轮（同一件事的另一种写法）。
    let mut before_turns: Vec<SessionNode> = Vec::new();
    let mut under_turn: Vec<Vec<SessionNode>> = vec![Vec::new(); turns.len()];
    for child in &node.children {
        let projected = project(child, events);
        match turns.iter().rposition(|t| child.fork_seq >= t.seq_start) {
            Some(i) => under_turn[i].push(projected),
            None => before_turns.push(projected),
        }
    }

    let branch_id = node.id.clone().unwrap_or_else(|| TRUNK_ID.to_string());
    let mut children = before_turns;
    for (i, turn) in turns.into_iter().enumerate() {
        let mut card = SessionNode::new(
            NodeKind::Turn,
            format!("{branch_id}#t{}", turn.turn),
            branch_id.clone(),
        );
        card.turn = Some(turn.turn);
        card.seq_start = Some(turn.seq_start);
        card.seq_end = Some(turn.seq_end);
        card.duration_ms = turn.duration_ms;
        card.user = turn.user;
        card.reply = Some(turn.reply);
        card.end = turn.end;
        card.end_detail = turn.end_detail;
        card.steps = turn.steps;
        card.children = std::mem::take(&mut under_turn[i]);
        children.push(card);
    }

    let mut root = SessionNode::new(NodeKind::Branch, branch_id.clone(), branch_id);
    root.label = node.label.clone();
    root.fork_seq = node.fork_seq;
    root.closed = node.closed.clone();
    root.resumed = node.resumed;
    root.children = children;
    root
}

/// 一条分支自己的轮（按 turn 升序）。
fn turns_of(events: &[SessionEvent], branch: Option<&str>) -> Vec<RawTurn> {
    // 一个分支内 turn 号单调递增，用 BTreeMap 顺便保证输出升序。
    let mut starts: BTreeMap<u32, u64> = BTreeMap::new();
    let mut ends: BTreeMap<u32, u64> = BTreeMap::new();
    let mut users: BTreeMap<u32, String> = BTreeMap::new();
    let mut replies: BTreeMap<u32, String> = BTreeMap::new();
    let mut labels: BTreeMap<u32, (String, Option<String>)> = BTreeMap::new();
    // 步明细单独收集（同一份事件流、同一条分支；见 `steps` 模块）
    let mut step_map = steps::collect(events, branch);

    // 当前开着的轮：事件按 seq 区间归属（user/message 不带 turn 号，只能这么归）。
    // 时长与 seq 区间同一口径：每个事件都推后界（有 turn/end 就是它，没有就是最后一个事件）。
    let mut times: BTreeMap<u32, (u64, u64)> = BTreeMap::new();
    let mut open: Option<u32> = None;
    for event in events.iter().filter(|e| e.branch.as_deref() == branch) {
        if let Some(turn) = open {
            // 每见到一个事件就推后界：没有 turn/end 的轮（中断/崩溃）也有合理区间。
            ends.insert(turn, event.seq);
            if let Some(span) = times.get_mut(&turn) {
                span.1 = event.time;
            }
        }
        match &event.data {
            SessionEventData::TurnStart { turn } => {
                starts.entry(*turn).or_insert(event.seq);
                ends.insert(*turn, event.seq);
                times.entry(*turn).or_insert((event.time, event.time));
                open = Some(*turn);
            }
            SessionEventData::TurnEnd { turn, reason } => {
                ends.insert(*turn, event.seq);
                labels.insert(*turn, end_label(reason));
                if open == Some(*turn) {
                    open = None;
                }
            }
            SessionEventData::UserMessage(message) => {
                // 主干没有用户发言：那条 user/message 是系统发的开讲指令（「开始本节」之类），
                // 不投影成「你」说的那句。支线里的才是用户自己问的。
                if branch.is_some() {
                    if let Some(turn) = open {
                        users.entry(turn).or_insert_with(|| message.content.clone());
                    }
                }
            }
            SessionEventData::AssistantMessage { message, .. } => {
                if let Some(turn) = open {
                    let text = message.text();
                    if !text.is_empty() {
                        let slot = replies.entry(turn).or_default();
                        if !slot.is_empty() {
                            slot.push_str("\n\n");
                        }
                        slot.push_str(&text);
                    }
                }
            }
            _ => {}
        }
    }

    starts
        .into_iter()
        .map(|(turn, seq_start)| {
            let (end, end_detail) = match labels.remove(&turn) {
                Some((kind, detail)) => (Some(kind), detail),
                None => (None, None),
            };
            RawTurn {
                turn,
                seq_start,
                seq_end: ends.get(&turn).copied().unwrap_or(seq_start),
                // 0 或没有时间戳（旧日志）→ None：界面上不报「0 秒」这种噪音
                duration_ms: times
                    .remove(&turn)
                    .and_then(|(start, last)| (last > start).then(|| last - start)),
                user: users.remove(&turn),
                reply: replies.remove(&turn).unwrap_or_default(),
                end,
                end_detail,
                steps: step_map.remove(&turn).unwrap_or_default(),
            }
        })
        .collect()
}

/// 结束原因 → (kind, 细节)。走 serde 而不是逐个匹配：cos 新增变体时这里自动跟上。
fn end_label(reason: &TurnEndReason) -> (String, Option<String>) {
    let value = serde_json::to_value(reason).unwrap_or(serde_json::Value::Null);
    let kind = value
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let detail = value
        .get("cause")
        .and_then(|cause| cause.get("kind"))
        .and_then(|v| v.as_str())
        .or_else(|| value.get("message").and_then(|v| v.as_str()))
        .map(str::to_string);
    (kind, detail)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fixture;
#[cfg(test)]
mod tests_steps;
