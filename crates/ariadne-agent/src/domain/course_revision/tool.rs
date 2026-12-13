//! `submit_course_revision`：提交课程改动清单（只出方案，不写库）。
//!
//! 编排层拿到清单后先干跑：事务内应用 → 整图校验 → 回滚；用户预览确认后才真正落库。

use std::pin::Pin;
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::{
    CourseRevisionSubmission, EDGE_KINDS, MAX_ADDED_EDGES, MAX_ADDED_NODES, MAX_MOVED_NODES,
    MAX_RENAMED_NODES, MAX_RETIRED_NODES, MAX_SPECS, PLACEMENTS,
};
use super::store::CourseRevisionStore;

fn revision_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "course_revision".into(),
            code: code.into(),
        },
    )
}

/// `submit_course_revision`：一次提交完整改动清单；允许空改动 + notes。
pub struct SubmitCourseRevisionTool {
    store: Arc<CourseRevisionStore>,
}

impl SubmitCourseRevisionTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<CourseRevisionStore>) -> Self {
        Self { store }
    }
}

impl Tool for SubmitCourseRevisionTool {
    fn name(&self) -> &'static str {
        "submit_course_revision"
    }

    fn description(&self) -> &'static str {
        "提交课程改动清单（只出方案，不写库；一个修订轮只收一份）。改动只针对用户点名的范围：\
         加节点 / 移节点 / 改名 / 撤下 / 加依赖边 / 写或改分章规格。每条改动都要给 reason。\
         规格不写 role / order_index / prereqs——这些由编排层按深度、阅读序、依赖边重算。\
         如果现有图已经够用、或结构约束（单个根 / 一级分支数 / 深度）下改不了，\
         传空改动并在 notes 里说明。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "add_nodes": {
                    "type": "array",
                    "maxItems": MAX_ADDED_NODES,
                    "description": "新增节点（挂到现有节点下）",
                    "items": {
                        "type": "object",
                        "properties": {
                            "label": { "type": "string", "description": "节点名（全图唯一）" },
                            "parent": { "type": "string", "description": "父节点名或 id" },
                            "placement": { "type": "string", "enum": PLACEMENTS, "description": "同级位置，缺省 last" },
                            "reference": { "type": "string", "description": "before / after 的参照兄弟名或 id" },
                            "evidence": { "type": "string", "enum": ["锚定依据", "仅联网源", "属推断待验"] },
                            "summary": { "type": "string", "description": "一句话概述" },
                            "sources": {
                                "type": "array",
                                "items": {
                                    "oneOf": [
                                        { "type": "string" },
                                        {
                                            "type": "object",
                                            "properties": {
                                                "id": { "type": "string" },
                                                "locator": { "type": "string" }
                                            },
                                            "required": ["id"]
                                        }
                                    ]
                                }
                            },
                            "reason": { "type": "string" }
                        },
                        "required": ["label", "parent", "evidence", "reason"]
                    }
                },
                "move_nodes": {
                    "type": "array",
                    "maxItems": MAX_MOVED_NODES,
                    "description": "移动 / 改挂载 / 重排现有节点",
                    "items": {
                        "type": "object",
                        "properties": {
                            "node": { "type": "string", "description": "节点名或 id" },
                            "parent": { "type": "string", "description": "新的父节点名或 id" },
                            "placement": { "type": "string", "enum": PLACEMENTS, "description": "同级位置，缺省 last" },
                            "reference": { "type": "string", "description": "before / after 的参照兄弟名或 id" },
                            "reason": { "type": "string" }
                        },
                        "required": ["node", "parent", "reason"]
                    }
                },
                "rename_nodes": {
                    "type": "array",
                    "maxItems": MAX_RENAMED_NODES,
                    "items": {
                        "type": "object",
                        "properties": {
                            "node": { "type": "string", "description": "节点名或 id" },
                            "label": { "type": "string", "description": "新名字（全图唯一）" },
                            "reason": { "type": "string" }
                        },
                        "required": ["node", "label", "reason"]
                    }
                },
                "retire_nodes": {
                    "type": "array",
                    "maxItems": MAX_RETIRED_NODES,
                    "description": "撤下节点（retire，可恢复；有子节点时先挪走子节点）",
                    "items": {
                        "type": "object",
                        "properties": {
                            "node": { "type": "string", "description": "节点名或 id" },
                            "reason": { "type": "string" }
                        },
                        "required": ["node", "reason"]
                    }
                },
                "add_edges": {
                    "type": "array",
                    "maxItems": MAX_ADDED_EDGES,
                    "description": "新增依赖边（前置 → 后继）",
                    "items": {
                        "type": "object",
                        "properties": {
                            "pre": { "type": "string", "description": "前置节点名或 id" },
                            "suc": { "type": "string", "description": "后继节点名或 id" },
                            "kind": { "type": "string", "enum": EDGE_KINDS },
                            "reason": { "type": "string" }
                        },
                        "required": ["pre", "suc", "reason"]
                    }
                },
                "specs": {
                    "type": "array",
                    "maxItems": MAX_SPECS,
                    "description": "写 / 改分章规格（目标 / 讲什么 / 不讲什么 / 验收 / 篇幅）",
                    "items": {
                        "type": "object",
                        "properties": {
                            "node": { "type": "string", "description": "节点名或 id；新节点用它的 label" },
                            "objectives": { "type": "array", "items": { "type": "string" } },
                            "scope_in": { "type": "array", "items": { "type": "string" } },
                            "scope_out": { "type": "array", "items": { "type": "string" } },
                            "terms": { "type": "array", "items": { "type": "string" }, "description": "只能引用术语表里已有的术语" },
                            "evidence_ids": { "type": "array", "items": { "type": "string" }, "description": "只能引用已有 / 已抓取的来源 id" },
                            "length_budget": { "type": "string" },
                            "acceptance": { "type": "array", "items": { "type": "string" } },
                            "reason": { "type": "string" }
                        },
                        "required": ["node", "objectives", "acceptance", "reason"]
                    }
                },
                "start_node": {
                    "type": "string",
                    "description": "可选：修订后的建议起点（节点名或 id）；重开课程时用它定位"
                },
                "notes": {
                    "type": "string",
                    "description": "没有可行改动时说明原因；有改动时也可写补充说明"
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
            let submission: CourseRevisionSubmission = match serde_json::from_value(arguments) {
                Ok(submission) => submission,
                Err(error) => {
                    let message = format!("课程修订参数解析失败：{error}");
                    store.record_rejection(message.clone());
                    return Ok(revision_error("COURSE_REVISION_ARGS", message));
                }
            };
            if let Err(error) = store.submit(submission) {
                store.record_rejection(error.clone());
                return Ok(revision_error("COURSE_REVISION_INVALID", error));
            }
            Ok(ToolOutcome::ok(format!(
                "已收改动清单：{}。编排层会先干跑校验，用户预览确认后才写库。",
                store.counts()
            )))
        })
    }
}
