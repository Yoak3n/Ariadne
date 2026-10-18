//! `write_card` 与卡片仓储：落卡（总体设计 5.4 / 5.8，门槛在工具层）。
//!
//! 仓储同时留两类痕迹：落下的卡（[`CardRecord`]）与被门槛拒收的尝试
//! （[`RejectedCard`]）。只留前者的话，事后分不清模型是「没想落」还是
//! 「想落被拦」——落卡判据就没法审计。
//!
//! 读法是**只读快照**（`list()` / `rejections()` 可重复读、不取走）：同轮既要落库又要报数。
//! 工具层的查重只管本轮内存，跨轮重复落卡由库级活跃唯一约束兜底
//! （pipeline 的 `db::write::flush_cards`）。两族约定见 [`crate::domain`] 的模块说明。

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use serde::{Deserialize, Serialize};

/// 落卡理由三类（工具层门槛：不符即拒）。
const REASONS: [&str; 3] = ["新概念", "用户标记", "可复用结论"];
/// 沉淀来源三类。
const ORIGINS: [&str; 3] = ["初始生成", "提问沉淀", "用户编写"];

/// 卡片记录（工具层写入；creator = 系统事实）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardRecord {
    /// 概念名。
    pub concept: String,
    /// 一句话表述（用户自己的话）。
    pub one_line: String,
    /// 挂载节点。
    pub anchor_node: String,
    /// 沉淀来源三类（初始生成 / 提问沉淀 / 用户编写）。
    pub origin: String,
    /// 落卡理由三类（新概念 / 用户标记 / 可复用结论）。
    pub reason: String,
    /// creator：角色（系统写入，模型自称不算）。
    pub creator_role: String,
    /// creator：turn（系统写入）。
    pub creator_turn: u32,
    /// creator：落卡所在的支线（主干为 `None`；系统写入）。
    ///
    /// 工具层不知道自己在哪条支线里跑，所以这个字段由**轮末的编排层**盖
    /// （见 [`CardRecord::stamp_branch`]）——术语追问要靠它回会话取完整回答。
    #[serde(default)]
    pub creator_branch: Option<String>,
}

impl CardRecord {
    /// 盖上「这条支线」的章（轮末由编排层调；`None` = 主干 / 生成线）。
    pub fn stamp_branch(&mut self, branch: Option<&str>) {
        self.creator_branch = branch.map(str::to_string);
    }
}

/// 被门槛拒收的落卡尝试（审计痕迹）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedCard {
    /// 概念名（模型想落的那张）。
    pub concept: String,
    /// 拒收码：`BAD_ARGS` / `GATE_REASON` / `GATE_SOURCE` / `GATE_DUPLICATE`。
    pub code: String,
    /// 拒收说明。
    pub detail: String,
    /// creator：角色（系统写入）。
    pub creator_role: String,
    /// creator：turn（系统写入）。
    pub creator_turn: u32,
}

/// 卡片仓储接缝（内存实现先跑通门槛逻辑；SQLite 实现接 schema，接口不变）。
#[derive(Default)]
pub struct CardStore {
    cards: Mutex<Vec<CardRecord>>,
    rejected: Mutex<Vec<RejectedCard>>,
}

impl CardStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 查重门槛：是否已有同概念卡。
    pub fn has_concept(&self, concept: &str) -> bool {
        self.cards
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.concept == concept)
    }

    /// 追加一张卡（调用方须先过查重门槛）。
    pub fn insert(&self, card: CardRecord) {
        self.cards.lock().unwrap().push(card);
    }

    /// 当前卡片数（验收计数用）。
    pub fn len(&self) -> usize {
        self.cards.lock().unwrap().len()
    }

    /// 当前全部卡片快照（落库用）。
    pub fn list(&self) -> Vec<CardRecord> {
        self.cards.lock().unwrap().clone()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 记录一次被门槛拒收的落卡尝试。
    pub fn record_rejection(&self, rejected: RejectedCard) {
        self.rejected.lock().unwrap().push(rejected);
    }

    /// 被拒尝试快照（落行为信号用）。
    pub fn rejections(&self) -> Vec<RejectedCard> {
        self.rejected.lock().unwrap().clone()
    }
}

/// 记录一次拒收并构造错误结果（拒收本身也是审计痕迹）。
fn reject_with(
    store: &CardStore,
    concept: &str,
    code: &str,
    detail: String,
    creator_role: &str,
    creator_turn: u32,
) -> ToolOutcome {
    store.record_rejection(RejectedCard {
        concept: concept.to_string(),
        code: code.to_string(),
        detail: detail.clone(),
        creator_role: creator_role.to_string(),
        creator_turn,
    });
    ToolOutcome::error(
        detail,
        ToolError {
            name: "write_card".into(),
            code: code.into(),
        },
    )
}

/// `write_card` —— 卡片落库工具：五字段 + 系统注入 creator。
///
/// 工具层门槛（真正的拦截点，不是提示词）：
/// 1. `reason` ∈ {新概念, 用户标记, 可复用结论}，否则拒绝；
/// 2. `source` ∈ {初始生成, 提问沉淀, 用户编写}，否则拒绝；
/// 3. 查重：同 `concept` 已有卡 → 拒绝新增（走更新路径）；
/// 4. `creator` 由系统写入（`run.caller.role` + `run.turn`），**不进参数表，模型自称不算**。
pub struct WriteCardTool {
    store: Arc<CardStore>,
}

impl WriteCardTool {
    /// 新建（挂到共享仓储）。
    pub fn new(store: Arc<CardStore>) -> Self {
        Self { store }
    }
}

impl Tool for WriteCardTool {
    fn name(&self) -> &'static str {
        "write_card"
    }

    fn description(&self) -> &'static str {
        "沉淀一张知识卡片（概念 + 一句话表述 + 挂载节点 + 来源 + 理由）。\
         reason 仅限：新概念 / 用户标记 / 可复用结论；source 仅限：初始生成 / 提问沉淀 / 用户编写；\
         已存在的概念请勿重复落卡。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "concept": { "type": "string", "description": "概念名" },
                "one_line": { "type": "string", "description": "一句话表述（用户自己的话）" },
                "anchor_node": { "type": "string", "description": "挂载到图上哪个节点" },
                "source": { "type": "string", "enum": ORIGINS, "description": "沉淀来源" },
                "reason": { "type": "string", "enum": REASONS, "description": "落卡理由（三类才落卡）" }
            },
            "required": ["concept", "one_line", "anchor_node", "source", "reason"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let store = self.store.clone();
        let arguments = run.arguments.clone();
        let creator_role = run.caller.role.clone();
        let creator_turn = run.turn;
        Box::pin(async move {
            let concept = arguments["concept"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();
            let one_line = arguments["one_line"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();
            let anchor_node = arguments["anchor_node"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();
            let source = arguments["source"].as_str().unwrap_or("").to_string();
            let reason = arguments["reason"].as_str().unwrap_or("").to_string();

            let reject = |code: &str, msg: String| {
                reject_with(&store, &concept, code, msg, &creator_role, creator_turn)
            };

            if concept.is_empty() || one_line.is_empty() || anchor_node.is_empty() {
                return Ok(reject(
                    "BAD_ARGS",
                    "concept / one_line / anchor_node 不能为空".into(),
                ));
            }
            if !REASONS.contains(&reason.as_str()) {
                return Ok(reject(
                    "GATE_REASON",
                    format!("落卡门槛：reason 必须是三类之一（新概念/用户标记/可复用结论），收到: {reason}"),
                ));
            }
            if !ORIGINS.contains(&source.as_str()) {
                return Ok(reject(
                    "GATE_SOURCE",
                    format!("落卡门槛：source 必须是三类之一（初始生成/提问沉淀/用户编写），收到: {source}"),
                ));
            }
            if store.has_concept(&concept) {
                return Ok(reject(
                    "GATE_DUPLICATE",
                    format!("落卡门槛：已存在同概念卡片「{concept}」——走更新路径，不新增"),
                ));
            }

            store.insert(CardRecord {
                concept: concept.clone(),
                one_line,
                anchor_node,
                origin: source,
                reason,
                creator_role: creator_role.clone(),
                creator_turn,
                // 支线由轮末编排层盖（工具层不知道自己在哪条支线里）
                creator_branch: None,
            });
            Ok(ToolOutcome::ok(format!(
                "已落卡: {concept}（creator: {creator_role}#turn{creator_turn}）"
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card_of(concept: &str) -> CardRecord {
        CardRecord {
            concept: concept.to_string(),
            one_line: "一句话".into(),
            anchor_node: "函数".into(),
            origin: "提问沉淀".into(),
            reason: "用户标记".into(),
            creator_role: "trunk".into(),
            creator_turn: 1,
            creator_branch: None,
        }
    }

    /// 支线章由编排层在轮末盖：工具层不知道自己在哪条支线里跑。
    #[test]
    fn branch_stamp_is_set_by_the_orchestrator() {
        let mut card = card_of("装饰器");
        assert_eq!(card.creator_branch, None, "工具层不填支线");
        card.stamp_branch(Some("br_1"));
        assert_eq!(card.creator_branch.as_deref(), Some("br_1"));
        card.stamp_branch(None);
        assert_eq!(card.creator_branch, None, "主干轮盖回 None");
    }

    /// 快照语义：`list()` / `rejections()` 不取走，可重复读（与 `take_*` 族相反）。
    #[test]
    fn reads_are_repeatable_snapshots() {
        let store = CardStore::new();
        store.insert(card_of("装饰器"));
        store.record_rejection(RejectedCard {
            concept: "闭包".into(),
            code: "GATE_REASON".into(),
            detail: "理由不合法".into(),
            creator_role: "trunk".into(),
            creator_turn: 1,
        });

        assert_eq!(store.list().len(), 1);
        assert_eq!(store.list().len(), 1, "快照读不消耗数据");
        assert_eq!(store.rejections().len(), 1);
        assert_eq!(store.rejections().len(), 1);
        assert!(store.has_concept("装饰器"));
    }
}
