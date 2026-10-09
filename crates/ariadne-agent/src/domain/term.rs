//! `mark_term`：登记/更新术语的**认识等级**与**一句话解释**（设计 5.7「术语表随聊更新」）。
//!
//! 为什么这是必要的：等级决定后续**解释深度与比喻复用**，解释则让 chip 的 hover
//! 有东西可显示。没有这条通道，术语表就只在 build 阶段写一次，随聊不变。
//!
//! 门槛在工具层（等级词表、术语名与解释的长度上限），落库在轮末统一 flush。
//!
//! 读法是**只读快照**（`list()` 可重复读、不取走）：同轮既要落库又要报数。两族约定见
//! [`crate::domain`] 的模块说明。

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::vocab::{FAMILIARITIES, MAX_DEFINITION, MAX_TERM};

/// 一条待落库的术语更新。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermNote {
    /// 术语名。
    pub term: String,
    /// 认识等级（[`FAMILIARITIES`] 之一）。
    pub familiarity: String,
    /// 一句话解释（可省略；省略时不改动库里已有的解释）。
    pub definition: Option<String>,
}

/// 术语更新仓储（工具写入，轮末 flush）。
#[derive(Default)]
pub struct TermStore {
    notes: Mutex<Vec<TermNote>>,
}

impl TermStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一条（调用方须先过校验）。
    pub fn add(&self, note: TermNote) {
        self.notes.lock().unwrap().push(note);
    }

    /// 快照（落库用）。
    pub fn list(&self) -> Vec<TermNote> {
        self.notes.lock().unwrap().clone()
    }
}

/// `mark_term` 工具。
pub struct MarkTermTool {
    store: Arc<TermStore>,
}

impl MarkTermTool {
    /// 新建（挂到共享仓储）。
    pub fn new(store: Arc<TermStore>) -> Self {
        Self { store }
    }
}

impl Tool for MarkTermTool {
    fn name(&self) -> &'static str {
        "mark_term"
    }

    fn description(&self) -> &'static str {
        "登记或更新术语的认识等级与**一句话解释**。\
         等级：新词首次出现登记为「没见过」；用户表示懂了/查过/见过 → 升级。\
         解释 ≤15 字、配一个贴身比喻，**必填**（chip 的 hover 就靠它）；\
         状态摘要里给了「已有解释」的术语，沿用同一套说法别换比喻。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "term": { "type": "string", "description": "术语名（照抄，别写成一句话）" },
                "familiarity": {
                    "type": "string",
                    "enum": FAMILIARITIES,
                    "description": "认识等级：没见过 / 见过 / 查过 / 已掌握"
                },
                "definition": {
                    "type": "string",
                    "description": "一句话解释（≤15 字，必填；已有解释时沿用原话）"
                }
            },
            "required": ["term", "familiarity", "definition"]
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
        Box::pin(async move {
            let term = arguments["term"].as_str().unwrap_or("").trim().to_string();
            let familiarity = arguments["familiarity"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();
            let definition = arguments["definition"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let reject = |code: &str, msg: String| {
                ToolOutcome::error(
                    msg,
                    ToolError {
                        name: "mark_term".into(),
                        code: code.into(),
                    },
                )
            };

            if term.is_empty() {
                return Ok(reject("BAD_ARGS", "term 不能为空".into()));
            }
            if term.chars().count() > MAX_TERM {
                return Ok(reject(
                    "BAD_ARGS",
                    format!(
                        "term 太长（{} 字 > {MAX_TERM}）：术语名不是句子",
                        term.chars().count()
                    ),
                ));
            }
            if !FAMILIARITIES.contains(&familiarity.as_str()) {
                return Ok(reject(
                    "GATE_FAMILIARITY",
                    format!("认识等级非法: {familiarity}（词表 {FAMILIARITIES:?}）"),
                ));
            }
            // 解释必填：chip 的 hover 全靠它，实测「可省略」就等于永远不填
            let Some(definition) = definition else {
                return Ok(reject(
                    "BAD_ARGS",
                    "definition 必填：给这个术语一句话解释（≤15 字）".into(),
                ));
            };
            if definition.chars().count() > MAX_DEFINITION {
                return Ok(reject(
                    "BAD_ARGS",
                    format!(
                        "definition 太长（{} 字 > {MAX_DEFINITION}）：要一句话，不是一段解释",
                        definition.chars().count()
                    ),
                ));
            }

            let said = format!("{term} → {familiarity}（{definition}）");
            store.add(TermNote {
                term,
                familiarity,
                definition: Some(definition),
            });
            Ok(ToolOutcome::ok(format!("已记下术语：{said}")))
        })
    }
}
