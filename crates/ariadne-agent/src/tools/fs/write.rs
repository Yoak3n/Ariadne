//! `write_file`：写入工作区内的文本文件（自动建父目录）。

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::paths::{tool_error, Workspace};

/// `write_file`：写入工作区内的文本文件（自动建父目录）。
pub struct WriteFileTool {
    ws: Workspace,
}

impl WriteFileTool {
    /// 以工作区建工具。
    pub fn new(ws: Workspace) -> Self {
        Self { ws }
    }
}

impl Tool for WriteFileTool {
    fn name(&self) -> &'static str {
        "write_file"
    }

    fn description(&self) -> &'static str {
        "把文本写入工作区内的文件，自动创建父目录（覆盖已有内容）"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "相对工作区根的路径" },
                "content": { "type": "string", "description": "要写入的完整文本" }
            },
            "required": ["path", "content"]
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
                return Ok(tool_error("write_file", "BAD_ARGS", "缺少参数 path"));
            };
            let Some(content) = args.get("content").and_then(|value| value.as_str()) else {
                return Ok(tool_error("write_file", "BAD_ARGS", "缺少参数 content"));
            };
            let path = match ws.resolve(raw) {
                Ok(path) => path,
                Err(error) => return Ok(tool_error("write_file", "OUT_OF_ROOT", error)),
            };
            if let Some(parent) = path.parent() {
                if let Err(error) = tokio::fs::create_dir_all(parent).await {
                    return Ok(tool_error(
                        "write_file",
                        "IO",
                        format!("创建目录 {} 失败：{error}", parent.display()),
                    ));
                }
            }
            match tokio::fs::write(&path, content.as_bytes()).await {
                Ok(()) => Ok(ToolOutcome::ok(format!(
                    "已写入 {}（{} 字节）",
                    path.display(),
                    content.len()
                ))),
                Err(error) => Ok(tool_error("write_file", "IO", format!("写入失败：{error}"))),
            }
        })
    }
}
