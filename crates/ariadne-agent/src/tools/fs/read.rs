//! `read_file`：读取工作区内的文本文件，返回带行号内容。

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::paths::{number_lines, tool_error, Workspace, MAX_READ_BYTES};

/// `read_file`：读取工作区内的文本文件，返回带行号内容。
pub struct ReadFileTool {
    ws: Workspace,
}

impl ReadFileTool {
    /// 以工作区建工具。
    pub fn new(ws: Workspace) -> Self {
        Self { ws }
    }
}

impl Tool for ReadFileTool {
    fn name(&self) -> &'static str {
        "read_file"
    }

    fn description(&self) -> &'static str {
        "读取工作区内的文本文件，返回带行号的内容（可用 offset/limit 分页）"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "相对工作区根的路径" },
                "offset": { "type": "integer", "description": "起始行（1 起，缺省 1）" },
                "limit": { "type": "integer", "description": "最多返回行数" }
            },
            "required": ["path"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> BoxFuture<'static, Result<ToolOutcome, ToolError>> {
        let ws = self.ws.clone();
        let args = run.arguments.clone();
        Box::pin(async move {
            let Some(raw) = args.get("path").and_then(|value| value.as_str()) else {
                return Ok(tool_error("read_file", "BAD_ARGS", "缺少参数 path"));
            };
            let path = match ws.resolve(raw) {
                Ok(path) => path,
                Err(error) => return Ok(tool_error("read_file", "OUT_OF_ROOT", error)),
            };
            let meta = match tokio::fs::metadata(&path).await {
                Ok(meta) => meta,
                Err(error) => {
                    return Ok(tool_error(
                        "read_file",
                        "NOT_FOUND",
                        format!("{}: {error}", path.display()),
                    ));
                }
            };
            if !meta.is_file() {
                return Ok(tool_error(
                    "read_file",
                    "NOT_A_FILE",
                    format!("不是文件：{}", path.display()),
                ));
            }
            if meta.len() > MAX_READ_BYTES {
                return Ok(tool_error(
                    "read_file",
                    "TOO_LARGE",
                    format!("文件 {} 字节，超过上限 {MAX_READ_BYTES}", meta.len()),
                ));
            }
            let content = match tokio::fs::read_to_string(&path).await {
                Ok(content) => content,
                Err(error) => {
                    return Ok(tool_error("read_file", "IO", format!("读取失败：{error}")));
                }
            };
            let offset = args
                .get("offset")
                .and_then(|value| value.as_u64())
                .unwrap_or(1)
                .max(1) as usize;
            let limit = args
                .get("limit")
                .and_then(|value| value.as_u64())
                .map(|v| v as usize);
            Ok(ToolOutcome::ok(number_lines(&content, offset, limit)))
        })
    }
}
