//! `submit_graph` / `finish_graph`：图谱分批提交与收尾。
//!
//! 为什么不要求模型在正文里写 ```json 围栏块：那是一个一次性的大文本产物，
//! 推理模型经常把预算花在思考上、正文为空，或者先去调别的工具；工具参数是
//! 模型更熟的形状，还能分批校验、逐批确认进度。结构校验仍由编排层做
//! （`graph/validate.rs`），这里只做批级门槛与合并。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::{
    GraphSubmission, MAX_EDGES_PER_CALL, MAX_NODES_PER_CALL, MAX_PATH_ENTRIES_PER_CALL,
    MAX_SOURCES_PER_CALL, MAX_TERMS_PER_CALL,
};
use super::store::GraphStore;

fn graph_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "graph".into(),
            code: code.into(),
        },
    )
}

/// `submit_graph`：分批提交节点 / 边 / 术语 / 来源 / 路径（按 id 合并）。
pub struct SubmitGraphTool {
    store: Arc<GraphStore>,
}

impl SubmitGraphTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<GraphStore>) -> Self {
        Self { store }
    }
}

impl Tool for SubmitGraphTool {
    fn name(&self) -> &'static str {
        "submit_graph"
    }

    fn description(&self) -> &'static str {
        "分批提交图谱（可多次调用，按 id 合并）。每批可带 nodes / edges / terms / sources / \
         path / path_entries 的任意子集：节点 ≤12、边/术语/来源/路径记录 ≤20。节点 id 与来源 \
         id 跨批次必须唯一。全部提交完后必须调用 finish_graph 收尾；结构校验与落库由编排层做。\
         不要把这些数据写进正文。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "nodes": {
                    "type": "array",
                    "maxItems": MAX_NODES_PER_CALL,
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string", "description": "图内短 id（跨批次唯一）" },
                            "label": { "type": "string", "description": "节点名（全图唯一）" },
                            "summary": { "type": "string", "description": "一句话概述" },
                            "parent": { "type": "string", "description": "父节点 id（根省略）" },
                            "depth": { "type": "integer", "minimum": 1, "maximum": 5 },
                            "tier": { "type": "string", "description": "学习 / 仅认识 / 指引 …" },
                            "evidence": { "type": "string", "enum": ["锚定依据", "仅联网源", "属推断待验"] },
                            "sources": {
                                "type": "array",
                                "items": {
                                    "oneOf": [
                                        { "type": "string" },
                                        {
                                            "type": "object",
                                            "properties": {
                                                "id": { "type": "string" },
                                                "locator": { "type": "string", "description": "章节 / 页码 / 段落" }
                                            },
                                            "required": ["id"]
                                        }
                                    ]
                                }
                            }
                        },
                        "required": ["id", "label", "evidence"]
                    }
                },
                "edges": {
                    "type": "array",
                    "maxItems": MAX_EDGES_PER_CALL,
                    "items": {
                        "type": "object",
                        "properties": {
                            "pre": { "type": "string", "description": "前置节点 id" },
                            "suc": { "type": "string", "description": "后继节点 id" },
                            "kind": { "type": "string", "enum": ["prereq", "related"] },
                            "note": {
                                "type": "string",
                                "description": "一句为什么：为什么它是前置 / 相关在哪（≤30 字）"
                            }
                        },
                        "required": ["pre", "suc"]
                    }
                },
                "terms": {
                    "type": "array",
                    "maxItems": MAX_TERMS_PER_CALL,
                    "items": {
                        "type": "object",
                        "properties": {
                            "term": { "type": "string" },
                            "aliases": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "常见叫法（英文名 / 缩写 / 译名），0–3 个；没有就不写"
                            },
                            "definition": { "type": "string", "description": "≤15 字的一句话解释（必写）" },
                            "familiarity": { "type": "string", "description": "没见过 / 见过 / 查过 / 已掌握" },
                            "node": { "type": "string", "description": "挂图节点 id" },
                            "prereqs": { "type": "array", "items": { "type": "string" } },
                            "source": { "type": "string", "description": "来源 id" }
                        },
                        "required": ["term"]
                    }
                },
                "sources": {
                    "type": "array",
                    "maxItems": MAX_SOURCES_PER_CALL,
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string", "description": "图内短 id（跨批次唯一）" },
                            "title": { "type": "string" },
                            "url": { "type": "string" },
                            "grade": { "type": "string", "enum": ["锚定", "目录级", "参考"] },
                            "fingerprint": { "type": "string", "description": "章节 / 定位指纹（回溯用）" }
                        },
                        "required": ["id", "title", "grade"]
                    }
                },
                "path": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "建议学习路径的起点与前几步（节点 id 序列）"
                },
                "path_entries": {
                    "type": "array",
                    "maxItems": MAX_PATH_ENTRIES_PER_CALL,
                    "items": {
                        "type": "object",
                        "properties": {
                            "kind": { "type": "string", "enum": ["digression", "pending"] },
                            "node": { "type": "string" },
                            "note": { "type": "string" }
                        },
                        "required": ["kind"]
                    }
                }
            }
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
            let batch: GraphSubmission = match serde_json::from_value(arguments) {
                Ok(batch) => batch,
                Err(error) => {
                    return Ok(graph_error(
                        "GRAPH_ARGS",
                        format!("参数形状不符：{error}（按 nodes/edges/terms/sources/path/path_entries 提交）"),
                    ));
                }
            };
            if let Err(error) = store.submit(batch) {
                return Ok(graph_error("GRAPH_INVALID", error));
            }
            Ok(ToolOutcome::ok(format!(
                "已收：{}。继续用 submit_graph 补全，全部提交后调用 finish_graph。",
                store.counts()
            )))
        })
    }
}

/// `finish_graph`：标记图谱提交完成（编排层随后做结构 / 证据校验与落库）。
pub struct FinishGraphTool {
    store: Arc<GraphStore>,
}

impl FinishGraphTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<GraphStore>) -> Self {
        Self { store }
    }
}

impl Tool for FinishGraphTool {
    fn name(&self) -> &'static str {
        "finish_graph"
    }

    fn description(&self) -> &'static str {
        "图谱提交收尾：所有节点 / 边 / 术语 / 来源都提交完后调用。之后编排层做结构校验、\
         教材锚点与证据门槛；不合规会打回，按违规清单修正后重新提交完整图谱。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }

    fn execute(
        &self,
        _ctx: &Context,
        _run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let store = self.store.clone();
        Box::pin(async move {
            match store.finish() {
                Ok(()) => Ok(ToolOutcome::ok(format!(
                    "已收尾：{}。编排层现在做结构 / 证据校验。",
                    store.counts()
                ))),
                Err(error) => Ok(graph_error("GRAPH_NOT_READY", error)),
            }
        })
    }
}
