//! `read_file`：读取工作区内的文本文件，返回带行号内容。
//!
//! **按行区间流式读**：教材正文可能超过旧版 2 MiB 整文件上限，但只要模型给了
//! `offset/limit`，就只读需要的那一段（不把整本书读进内存）。

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;
use tokio::io::{AsyncBufReadExt, BufReader};

use super::paths::{tool_error, Workspace};

/// 模型没给 `limit` 时的缺省行数。
const DEFAULT_READ_LINES: usize = 2000;
/// 单次最多返回的行数（模型给更大也截到这里）。
const MAX_READ_LINES: usize = 5000;
/// 单行最多保留的字符数（防止压缩过的长行把工具输出撑爆）。
const MAX_LINE_CHARS: usize = 2000;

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
        "读取工作区内的文本文件，返回带行号的内容（用 offset/limit 读指定区间）"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "相对工作区根的路径" },
                "offset": { "type": "integer", "description": "起始行（1 起，缺省 1）" },
                "limit": { "type": "integer", "description": "最多返回行数（缺省 2000，上限 5000）" }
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
            let offset = args
                .get("offset")
                .and_then(|value| value.as_u64())
                .unwrap_or(1)
                .max(1) as usize;
            let limit = args
                .get("limit")
                .and_then(|value| value.as_u64())
                .map(|v| v as usize)
                .unwrap_or(DEFAULT_READ_LINES)
                .clamp(1, MAX_READ_LINES);

            let file = match tokio::fs::File::open(&path).await {
                Ok(file) => file,
                Err(error) => {
                    return Ok(tool_error("read_file", "IO", format!("读取失败：{error}")));
                }
            };
            let mut lines = BufReader::new(file).lines();
            let mut out = String::new();
            let mut index = 0usize;
            let mut taken = 0usize;
            loop {
                let line = match lines.next_line().await {
                    Ok(Some(line)) => line,
                    Ok(None) => break,
                    Err(error) => {
                        return Ok(tool_error("read_file", "IO", format!("读取失败：{error}")));
                    }
                };
                index += 1;
                if index < offset {
                    continue;
                }
                if taken >= limit {
                    out.push_str("…（已到本次返回上限；用 offset 继续）\n");
                    break;
                }
                out.push_str(&format!("{index:>5}\t{}\n", truncate_line(&line)));
                taken += 1;
            }
            Ok(ToolOutcome::ok(out))
        })
    }
}

/// 单行超长时截断（按字符，不切坏 UTF-8）。
fn truncate_line(line: &str) -> String {
    if line.chars().count() <= MAX_LINE_CHARS {
        return line.to_string();
    }
    let mut out: String = line.chars().take(MAX_LINE_CHARS).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(tag: &str) -> (Workspace, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("ariadne-read-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        (Workspace::new(&root), root)
    }

    #[tokio::test]
    async fn reads_only_the_requested_line_range() {
        let (ws, root) = workspace("range");
        std::fs::write(root.join("book.md"), "一\n二\n三\n四\n").unwrap();
        let tool = ReadFileTool::new(ws);
        let run = ToolRun {
            call_id: "c1".into(),
            name: "read_file".into(),
            arguments: serde_json::json!({ "path": "book.md", "offset": 2, "limit": 2 }),
            turn: 1,
            step: 1,
            caller: cos::tools::ToolCaller {
                role: "test".into(),
            },
        };
        let out = tool.execute(&Context::root(), &run).await.unwrap();
        assert!(out.content.contains("    2\t二"));
        assert!(out.content.contains("    3\t三"));
        assert!(!out.content.contains("一"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn long_lines_are_truncated_without_splitting_utf8() {
        let line = "汉".repeat(MAX_LINE_CHARS + 10);
        let cut = truncate_line(&line);
        assert_eq!(cut.chars().count(), MAX_LINE_CHARS + 1);
        assert!(cut.ends_with('…'));
    }
}
