//! 领域工具：`write_card`（总体设计 5.4 / 5.8：门槛在工具层，prompt 只引导）。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use crate::store::{CardRecord, CardStore, RejectedCard};

/// 落卡理由三类（工具层门槛：不符即拒）。
const REASONS: [&str; 3] = ["新概念", "用户标记", "可复用结论"];
/// 沉淀来源三类。
const ORIGINS: [&str; 3] = ["初始生成", "提问沉淀", "用户编写"];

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
            let concept = arguments["concept"].as_str().unwrap_or("").trim().to_string();
            let one_line = arguments["one_line"].as_str().unwrap_or("").trim().to_string();
            let anchor_node = arguments["anchor_node"].as_str().unwrap_or("").trim().to_string();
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
            });
            Ok(ToolOutcome::ok(format!(
                "已落卡: {concept}（creator: {creator_role}#turn{creator_turn}）"
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use cos::tools::ToolCaller;

    use super::*;

    fn run_with(arguments: serde_json::Value, role: &str, turn: u32) -> ToolRun {
        ToolRun {
            call_id: "c1".into(),
            name: "write_card".into(),
            arguments,
            turn,
            step: 1,
            caller: ToolCaller {
                role: role.into(),
            },
        }
    }

    fn good_args() -> serde_json::Value {
        serde_json::json!({
            "concept": "装饰器",
            "one_line": "给函数套壳的语法糖",
            "anchor_node": "C9",
            "source": "提问沉淀",
            "reason": "用户标记"
        })
    }

    #[tokio::test]
    async fn gate_rejects_bad_reason() {
        let store = Arc::new(CardStore::new());
        let tool = WriteCardTool::new(store.clone());
        let mut args = good_args();
        args["reason"] = serde_json::json!("我觉得重要");
        let outcome = tool
            .execute(&Context::root(), &run_with(args, "trunk", 3))
            .await
            .unwrap();
        assert!(outcome.is_error);
        assert_eq!(outcome.error.unwrap().code, "GATE_REASON");
        assert!(store.is_empty());
    }

    #[tokio::test]
    async fn gate_rejects_duplicate_concept() {
        let store = Arc::new(CardStore::new());
        let tool = WriteCardTool::new(store.clone());
        let ctx = Context::root();
        let first = tool
            .execute(&ctx, &run_with(good_args(), "gen", 1))
            .await
            .unwrap();
        assert!(!first.is_error);
        let second = tool
            .execute(&ctx, &run_with(good_args(), "trunk", 2))
            .await
            .unwrap();
        assert!(second.is_error);
        assert_eq!(second.error.unwrap().code, "GATE_DUPLICATE");
        assert_eq!(store.len(), 1);
    }

    #[tokio::test]
    async fn creator_comes_from_system_caller() {
        let store = Arc::new(CardStore::new());
        let tool = WriteCardTool::new(store.clone());
        let outcome = tool
            .execute(&Context::root(), &run_with(good_args(), "gen", 7))
            .await
            .unwrap();
        assert!(!outcome.is_error);
        assert!(outcome.content.contains("gen#turn7"));
    }

    /// 被拒的落卡尝试要留痕——否则事后分不清「没想落」与「想落被拦」。
    #[tokio::test]
    async fn rejection_is_recorded_for_audit() {
        let store = Arc::new(CardStore::new());
        let tool = WriteCardTool::new(store.clone());
        let mut args = good_args();
        args["reason"] = serde_json::json!("我觉得重要");
        let _ = tool
            .execute(&Context::root(), &run_with(args, "trunk", 3))
            .await
            .unwrap();

        let rejected = store.rejections();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].code, "GATE_REASON");
        assert_eq!(rejected[0].creator_role, "trunk");
        assert_eq!(rejected[0].creator_turn, 3);
        assert!(store.is_empty(), "被拒的卡不应落进仓储");
    }
}
