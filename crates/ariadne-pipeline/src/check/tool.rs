//! `submit_verdict`：费曼检查的唯一工具。
//!
//! 工具层门槛是本线的真门槛（提示词只引导）：判定词表 + 引用必须在邻域内 +
//! 写了条目就得写清说明，由 [`super::verdict::validate`] 判定，违规**拒收**。
//! 判定交给系统落库，模型不直接写库——和落卡同一条授权切面。

use std::collections::HashSet;
use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::verdict::{validate, MissingItem, Verdict, VerdictStore, VERDICTS, WrongItem};

/// 解析工具参数为人读结构（缺字段按空处理——空数组是合法的「没写」）。
fn parse(arguments: &serde_json::Value) -> Verdict {
    let strings = |key: &str| -> Vec<String> {
        arguments[key]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let missing = arguments["missing"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|v| MissingItem {
                    node: v["node"].as_str().unwrap_or("").trim().to_string(),
                    why: v["why"].as_str().unwrap_or("").trim().to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    let wrong = arguments["wrong"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|v| WrongItem {
                    point: v["point"].as_str().unwrap_or("").trim().to_string(),
                    fix: v["fix"].as_str().unwrap_or("").trim().to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    Verdict {
        verdict: arguments["verdict"].as_str().unwrap_or("").trim().to_string(),
        covered: strings("covered"),
        missing,
        wrong,
        advice: arguments["advice"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    }
}

/// `submit_verdict` 工具。
pub struct SubmitVerdictTool {
    /// 本次检查邻域里的节点原名（引用不得越界）。
    known: Arc<HashSet<String>>,
    store: Arc<VerdictStore>,
}

/// 清单里的名字（排序后拼一行；拒收时直接给模型，省得它再猜）。
fn allowed_names(known: &HashSet<String>) -> String {
    let mut names: Vec<&str> = known.iter().map(String::as_str).collect();
    names.sort_unstable();
    if names.is_empty() {
        return "（本次邻域没有可引用的节点：组成部件与直接前置都是空的）".to_string();
    }
    names.join("、")
}

impl SubmitVerdictTool {
    /// 新建（挂到共享仓储；`known` 来自本轮邻域）。
    pub fn new(known: Arc<HashSet<String>>, store: Arc<VerdictStore>) -> Self {
        Self { known, store }
    }
}

impl Tool for SubmitVerdictTool {
    fn name(&self) -> &'static str {
        "submit_verdict"
    }

    fn description(&self) -> &'static str {
        "提交这次费曼检查的结论：判定（讲清了 / 差一点 / 没讲清）
         + 讲到的部件（covered）+ 没讲到的（missing）+ 讲错的（wrong）+ 一句建议。
         引用只能照抄 system「概念邻域」里出现过的节点原名；清单外的概念写进 advice / wrong。
         判定是差一点 / 没讲清时，missing + wrong 不能同时为空。一轮只提交一次。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "verdict": { "type": "string", "enum": VERDICTS, "description": "判定档位" },
                "covered": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "讲到了的部件 / 前置（节点原名，照抄邻域）"
                },
                "missing": {
                    "type": "array",
                    "description": "没讲到的部件 / 前置",
                    "items": {
                        "type": "object",
                        "properties": {
                            "node": { "type": "string", "description": "节点原名" },
                            "why": { "type": "string", "description": "缺什么（一句话）" }
                        },
                        "required": ["node", "why"]
                    }
                },
                "wrong": {
                    "type": "array",
                    "description": "讲错的地方",
                    "items": {
                        "type": "object",
                        "properties": {
                            "point": { "type": "string", "description": "错在哪" },
                            "fix": { "type": "string", "description": "怎么改" }
                        },
                        "required": ["point", "fix"]
                    }
                },
                "advice": { "type": "string", "description": "下一步建议（一句话，可省）" }
            },
            "required": ["verdict"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let known = self.known.clone();
        let store = self.store.clone();
        let arguments = run.arguments.clone();
        Box::pin(async move {
            let verdict = parse(&arguments);
            let reject = |store: &VerdictStore, code: &str, message: String| {
                store.record_rejection(code, &message);
                ToolOutcome::error(
                    message,
                    ToolError {
                        name: "submit_verdict".into(),
                        code: code.into(),
                    },
                )
            };

            if let Err(message) = validate(&verdict, &known) {
                // 拒收时把清单直接摆出来：模型第一次跑会把清单外的概念写进 missing，
                // 只说「不在邻域里」它还会再猜一次；把允许的名字给它，一次就能改对。
                let message = format!("{message}。本次清单里的名字：{}", allowed_names(&known));
                return Ok(reject(&store, "GATE_VERDICT", message));
            }
            if !store.submit(verdict.clone()) {
                return Ok(reject(
                    &store,
                    "GATE_JOIN",
                    "本轮已经提交过判定，一轮只提交一次".into(),
                ));
            }
            Ok(ToolOutcome::ok(format!(
                "已收下判定：{}（缺 {} / 错 {}）",
                verdict.verdict,
                verdict.missing.len(),
                verdict.wrong.len()
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use cos::tools::ToolCaller;

    use super::*;

    fn run_with(arguments: serde_json::Value) -> ToolRun {
        ToolRun {
            call_id: "c1".into(),
            name: "submit_verdict".into(),
            arguments,
            turn: 1,
            step: 1,
            caller: ToolCaller {
                role: "check".into(),
            },
        }
    }

    fn known() -> Arc<HashSet<String>> {
        Arc::new(
            ["参数与返回值", "作用域"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        )
    }

    fn good_args() -> serde_json::Value {
        serde_json::json!({
            "verdict": "差一点",
            "covered": ["参数与返回值"],
            "missing": [{ "node": "作用域", "why": "没提局部与全局的区别" }],
            "wrong": []
        })
    }

    #[tokio::test]
    async fn accepts_a_well_formed_verdict() {
        let store = Arc::new(VerdictStore::new());
        let tool = SubmitVerdictTool::new(known(), store.clone());
        let outcome = tool
            .execute(&Context::root(), &run_with(good_args()))
            .await
            .unwrap();
        assert!(!outcome.is_error, "{outcome:?}");
        let taken = store.take().unwrap();
        assert_eq!(taken.missing.len(), 1);
        assert!(store.rejections().is_empty());
    }

    #[tokio::test]
    async fn rejects_out_of_neighborhood_reference_and_records_it() {
        let store = Arc::new(VerdictStore::new());
        let tool = SubmitVerdictTool::new(known(), store.clone());
        let mut args = good_args();
        args["missing"] = serde_json::json!([{ "node": "闭包", "why": "没提" }]);
        let outcome = tool
            .execute(&Context::root(), &run_with(args))
            .await
            .unwrap();
        assert!(outcome.is_error);
        assert_eq!(outcome.error.unwrap().code, "GATE_VERDICT");
        // 拒收信息要把清单摆出来，模型才能一次改对
        assert!(outcome.content.contains("参数与返回值"), "{}", outcome.content);
        assert!(store.take().is_none(), "被拒的判定不应入库");
        assert_eq!(store.rejections().len(), 1);
    }

    #[tokio::test]
    async fn second_submission_in_the_same_turn_is_rejected() {
        let store = Arc::new(VerdictStore::new());
        let tool = SubmitVerdictTool::new(known(), store.clone());
        let ctx = Context::root();
        assert!(!tool.execute(&ctx, &run_with(good_args())).await.unwrap().is_error);
        let second = tool.execute(&ctx, &run_with(good_args())).await.unwrap();
        assert!(second.is_error);
        assert_eq!(second.error.unwrap().code, "GATE_JOIN");
    }
}
