//! 文件系统工具：`read_file` / `write_file` / `list_dir` / `glob`。
//!
//! 所有路径都经 [`Workspace`] 解析并被约束在根目录内：`..` 逃逸与根外绝对路径直接拒绝。
//! 工具错误一律做成 `ToolOutcome::error`（模型可见），不 panic。

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

/// 单文件读取上限（字节）。
const MAX_READ_BYTES: u64 = 2 * 1024 * 1024;

/// 工作区根：文件工具的路径围栏。
#[derive(Clone)]
pub struct Workspace {
    root: Arc<PathBuf>,
}

impl Workspace {
    /// 以 `root` 建工作区；能 canonicalize 就 canonicalize（消除符号链接/相对前缀）。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let root = root.canonicalize().unwrap_or(root);
        Self {
            root: Arc::new(root),
        }
    }

    /// 根目录。
    pub fn root(&self) -> &Path {
        self.root.as_path()
    }

    /// 把模型给的路径解析成根内的绝对路径；越界报错。
    pub fn resolve(&self, raw: &str) -> Result<PathBuf, String> {
        if raw.is_empty() {
            return Err("路径为空".into());
        }
        let candidate = Path::new(raw);
        let joined = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            self.root.join(candidate)
        };
        let normalized = normalize(&joined);
        if !normalized.starts_with(self.root.as_path()) {
            return Err(format!("路径越界（工作区根：{}）", self.root.display()));
        }
        Ok(normalized)
    }
}

/// 词法规范化：去掉 `.`、就地消解 `..`（不碰文件系统）。
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 构造模型可见的工具错误结果。
fn tool_error(tool: &'static str, code: &str, message: impl Into<String>) -> ToolOutcome {
    let message = message.into();
    ToolOutcome::error(
        message,
        ToolError {
            name: tool.into(),
            code: code.into(),
        },
    )
}

/// 带行号切片：`offset` 为 1 起，`limit` 为行数上限。
fn number_lines(content: &str, offset: usize, limit: Option<usize>) -> String {
    let mut out = String::new();
    for (index, line) in content.lines().enumerate().skip(offset - 1) {
        if let Some(limit) = limit {
            if index + 1 > offset - 1 + limit {
                break;
            }
        }
        out.push_str(&format!("{:>5}\t{line}\n", index + 1));
    }
    out
}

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
            let limit = args.get("limit").and_then(|value| value.as_u64()).map(|v| v as usize);
            Ok(ToolOutcome::ok(number_lines(&content, offset, limit)))
        })
    }
}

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
            let raw = args.get("path").and_then(|value| value.as_str()).unwrap_or(".");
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
#[allow(clippy::too_many_arguments)]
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
            out.push(format!("{} [{}] {}", if kind == "dir" { "📁" } else { "📄" }, kind, size_marker(size, display)));
            if recursive && path.is_dir() {
                walk(&path, ws, depth + 1, recursive, out).await;
            }
        }
    })
}

/// 文件大小 → 可读后缀。
fn size_marker(size: u64, _display: String) -> String {
    if size == 0 {
        String::new()
    } else {
        format!("{size}B")
    }
}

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
                return Ok(tool_error("glob", "OUT_OF_ROOT", "模式不能是绝对路径或含 `..`"));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ws(tag: &str) -> (Workspace, PathBuf) {
        let root = std::env::temp_dir().join(format!("ariadne-fs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        (Workspace::new(&root), root)
    }

    #[test]
    fn resolve_rejects_escape() {
        let (ws, root) = temp_ws("escape");
        assert!(ws.resolve("../outside").is_err());
        assert!(ws.resolve("sub/../../outside").is_err());
        assert_eq!(ws.resolve("sub/a.txt").unwrap(), root.join("sub/a.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn numbers_lines_with_offset_and_limit() {
        assert_eq!(number_lines("a\nb\nc\nd", 2, Some(2)), "    2\tb\n    3\tc\n");
    }
}
