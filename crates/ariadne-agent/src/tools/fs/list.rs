//! `list_dir`：列出工作区内目录的条目（`recursive` 可选）。

use std::path::Path;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::paths::{tool_error, Workspace};

/// `list_dir`：列出工作区内目录的条目（`recursive` 可选）。
pub struct ListDirTool {
    ws: Workspace,
}

impl ListDirTool {
    /// 以工作区建工具。
    pub fn new(ws: Workspace) -> Self {
        Self { ws }
    }
}

impl Tool for ListDirTool {
    fn name(&self) -> &'static str {
        "list_dir"
    }

    fn description(&self) -> &'static str {
        "列出工作区内目录的条目（名称 / 类型 / 大小）；recursive=true 递归列出"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "相对工作区根的目录，缺省为根" },
                "recursive": { "type": "boolean", "description": "是否递归，缺省 false" }
            }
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
            let raw = args
                .get("path")
                .and_then(|value| value.as_str())
                .unwrap_or(".");
            let recursive = args
                .get("recursive")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let path = match ws.resolve(raw) {
                Ok(path) => path,
                Err(error) => return Ok(tool_error("list_dir", "OUT_OF_ROOT", error)),
            };
            if !path.is_dir() {
                return Ok(tool_error(
                    "list_dir",
                    "NOT_A_DIR",
                    format!("不是目录：{}", path.display()),
                ));
            }
            let mut entries = Vec::new();
            walk(&path, &ws, 0, recursive, &mut entries).await;
            if entries.is_empty() {
                return Ok(ToolOutcome::ok("（空）"));
            }
            entries.sort();
            Ok(ToolOutcome::ok(entries.join("\n")))
        })
    }
}

/// 递归列目录（深度上限 32，防环）。
fn walk<'a>(
    dir: &'a Path,
    ws: &'a Workspace,
    depth: usize,
    recursive: bool,
    out: &'a mut Vec<String>,
) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        if depth > 32 {
            return;
        }
        let mut reader = match tokio::fs::read_dir(dir).await {
            Ok(reader) => reader,
            Err(error) => {
                out.push(format!("{}: 读取失败：{error}", dir.display()));
                return;
            }
        };
        while let Ok(Some(entry)) = reader.next_entry().await {
            let path = entry.path();
            let display = path
                .strip_prefix(ws.root())
                .unwrap_or(&path)
                .display()
                .to_string();
            let meta = entry.metadata().await;
            let (kind, size) = match &meta {
                Ok(meta) if meta.is_dir() => ("dir", 0),
                Ok(meta) => ("file", meta.len()),
                Err(_) => ("?", 0),
            };
            out.push(entry_line(kind, &display, size));
            if recursive && path.is_dir() {
                walk(&path, ws, depth + 1, recursive, out).await;
            }
        }
    })
}

/// 一条目录项：名称 + 类型 +（可选）大小。
///
/// 名称必须在这里拼回去——少了它，模型只能看见「📄 [file] 10080B」，
/// 拿不到任何路径（实测它会退化成 `ls` / `find` 瞎猜）。
fn entry_line(kind: &str, display: &str, size: u64) -> String {
    let emoji = if kind == "dir" { "📁" } else { "📄" };
    let size = if size == 0 {
        String::new()
    } else {
        format!(" ({size}B)")
    };
    format!("{emoji} [{kind}] {display}{size}")
}

#[cfg(test)]
mod tests {
    use super::entry_line;

    #[test]
    fn entry_line_keeps_the_name() {
        assert_eq!(
            entry_line("file", "notes.md", 1024),
            "📄 [file] notes.md (1024B)"
        );
        assert_eq!(entry_line("dir", "sources", 0), "📁 [dir] sources");
        assert_eq!(entry_line("?", "lost", 0), "📄 [?] lost");
    }
}
