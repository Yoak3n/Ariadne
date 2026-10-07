//! `glob`：按 glob 模式（相对工作区根）匹配文件。

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::paths::{tool_error, Workspace};

/// `glob`：按 glob 模式（相对工作区根）匹配文件。
pub struct GlobTool {
    ws: Workspace,
}

impl GlobTool {
    /// 以工作区建工具。
    pub fn new(ws: Workspace) -> Self {
        Self { ws }
    }
}

impl Tool for GlobTool {
    fn name(&self) -> &'static str {
        "glob"
    }

    fn description(&self) -> &'static str {
        "按 glob 模式匹配工作区内的文件（如 `src/**/*.rs`），返回相对路径"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": { "type": "string", "description": "相对工作区根的 glob 模式" },
                "limit": { "type": "integer", "description": "最多返回条数，缺省 200" }
            },
            "required": ["pattern"]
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
            let Some(pattern) = args.get("pattern").and_then(|value| value.as_str()) else {
                return Ok(tool_error("glob", "BAD_ARGS", "缺少参数 pattern"));
            };
            if pattern.starts_with('/') || pattern.split('/').any(|part| part == "..") {
                return Ok(tool_error(
                    "glob",
                    "OUT_OF_ROOT",
                    "模式不能是绝对路径或含 `..`",
                ));
            }
            let limit = args
                .get("limit")
                .and_then(|value| value.as_u64())
                .unwrap_or(200) as usize;
            let full = ws.root().join(pattern);
            let full = full.to_string_lossy().to_string();
            let mut matches = Vec::new();
            let entries = match glob::glob(&full) {
                Ok(entries) => entries,
                Err(error) => return Ok(tool_error("glob", "BAD_PATTERN", error.to_string())),
            };
            for entry in entries.flatten() {
                if !entry.starts_with(ws.root()) {
                    continue;
                }
                let relative = entry.strip_prefix(ws.root()).unwrap_or(&entry);
                matches.push(relative.display().to_string());
                if matches.len() >= limit {
                    break;
                }
            }
            if matches.is_empty() {
                return Ok(ToolOutcome::ok("（无匹配）"));
            }
            matches.sort();
            Ok(ToolOutcome::ok(matches.join("\n")))
        })
    }
}
