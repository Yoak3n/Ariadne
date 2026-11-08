//! `search_text`：在工作区里按子串找文本（大小写不敏感，返回 `path:line: text`）。
//!
//! 教学线用来在整本教材里定位「第 3 章 / scheduler」这类 `locator`，再让
//! `read_file` 读命中附近的区间——比让模型整本书读一遍便宜，也比猜行号可靠。

use std::path::{Path, PathBuf};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::paths::{tool_error, Workspace};

/// 单次搜索最多返回的命中数（模型给更大也截到这里）。
const MAX_HITS: usize = 200;
/// 单次搜索最多扫的文件数（防止在大仓库里卡住）。
const MAX_FILES: usize = 5000;
/// 跳过超过这个大小的文件（正文/源码文件通常远小于它）。
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// 命中行最多保留的字符数。
const MAX_LINE_CHARS: usize = 300;

/// `search_text`：工作区内按子串搜索文本。
pub struct SearchTextTool {
    ws: Workspace,
}

impl SearchTextTool {
    /// 以工作区建工具。
    pub fn new(ws: Workspace) -> Self {
        Self { ws }
    }
}

impl Tool for SearchTextTool {
    fn name(&self) -> &'static str {
        "search_text"
    }

    fn description(&self) -> &'static str {
        "在工作区里按子串搜索文本（大小写不敏感），返回 path:line: text；\
         用来在整本教材/源码里定位章节或函数，再用 read_file 读附近区间。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": { "type": "string", "description": "要找的子串（不支持正则）" },
                "path": { "type": "string", "description": "搜索起点（相对工作区根；缺省 .）" },
                "max_hits": { "type": "integer", "description": "最多返回多少条（缺省 50，上限 200）" },
                "ignore_case": { "type": "boolean", "description": "是否忽略大小写（缺省 true）" }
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
                return Ok(tool_error("search_text", "BAD_ARGS", "缺少参数 pattern"));
            };
            let pattern = pattern.trim();
            if pattern.is_empty() {
                return Ok(tool_error("search_text", "BAD_ARGS", "pattern 不能为空"));
            }
            let raw = args
                .get("path")
                .and_then(|value| value.as_str())
                .unwrap_or(".");
            let start = match ws.resolve(raw) {
                Ok(path) => path,
                Err(error) => return Ok(tool_error("search_text", "OUT_OF_ROOT", error)),
            };
            let max_hits = args
                .get("max_hits")
                .and_then(|value| value.as_u64())
                .map(|v| v as usize)
                .unwrap_or(50)
                .clamp(1, MAX_HITS);
            let ignore_case = args
                .get("ignore_case")
                .and_then(|value| value.as_bool())
                .unwrap_or(true);
            let needle = if ignore_case {
                pattern.to_lowercase()
            } else {
                pattern.to_string()
            };

            let files = collect_files(&start).await;
            let scanned = files.len();
            let mut hits = Vec::new();
            for file in files {
                if hits.len() >= max_hits {
                    break;
                }
                let Ok(meta) = tokio::fs::metadata(&file).await else {
                    continue;
                };
                if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
                    continue;
                }
                let Ok(content) = tokio::fs::read_to_string(&file).await else {
                    continue;
                };
                for (index, line) in content.lines().enumerate() {
                    let haystack = if ignore_case {
                        line.to_lowercase()
                    } else {
                        line.to_string()
                    };
                    if !haystack.contains(&needle) {
                        continue;
                    }
                    let relative = file
                        .strip_prefix(ws.root())
                        .unwrap_or(&file)
                        .display()
                        .to_string()
                        .replace('\\', "/");
                    hits.push(format!("{relative}:{}: {}", index + 1, truncate_line(line)));
                    if hits.len() >= max_hits {
                        break;
                    }
                }
            }

            if hits.is_empty() {
                return Ok(ToolOutcome::ok(format!(
                    "没有找到「{pattern}」（扫描 {scanned} 个文件）"
                )));
            }
            let mut out = hits.join("\n");
            if hits.len() >= max_hits {
                out.push_str(&format!("\n…（已到 {max_hits} 条上限）"));
            }
            if scanned >= MAX_FILES {
                out.push_str(&format!("\n…（只扫了前 {MAX_FILES} 个文件）"));
            }
            Ok(ToolOutcome::ok(out))
        })
    }
}

/// 收集起点下的文件（文件就是它自己；目录递归，跳过 `.git`）。
async fn collect_files(start: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(meta) = tokio::fs::metadata(start).await else {
        return out;
    };
    if meta.is_file() {
        out.push(start.to_path_buf());
        return out;
    }
    let mut stack = vec![start.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if out.len() >= MAX_FILES {
            break;
        }
        let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            if out.len() >= MAX_FILES {
                break;
            }
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == ".git" || name == "target" || name == "node_modules" {
                continue;
            }
            match entry.file_type().await {
                Ok(kind) if kind.is_dir() => stack.push(path),
                Ok(kind) if kind.is_file() => out.push(path),
                _ => {}
            }
        }
    }
    out
}

fn truncate_line(line: &str) -> String {
    if line.chars().count() <= MAX_LINE_CHARS {
        return line.trim().to_string();
    }
    let mut out: String = line.chars().take(MAX_LINE_CHARS).collect();
    out.push('…');
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(tag: &str) -> (Workspace, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("ariadne-search-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("kernel")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        (Workspace::new(&root), root)
    }

    fn run(args: serde_json::Value) -> ToolRun {
        ToolRun {
            call_id: "c1".into(),
            name: "search_text".into(),
            arguments: args,
            turn: 1,
            step: 1,
            caller: cos::tools::ToolCaller {
                role: "test".into(),
            },
        }
    }

    #[tokio::test]
    async fn finds_lines_with_paths_and_skips_git() {
        let (ws, root) = workspace("find");
        std::fs::write(root.join("kernel/proc.c"), "int scheduler(void)\n{\n}\n").unwrap();
        std::fs::write(root.join(".git/config"), "scheduler\n").unwrap();
        let tool = SearchTextTool::new(ws);
        let out = tool
            .execute(
                &Context::root(),
                &run(serde_json::json!({"pattern": "SCHEDULER"})),
            )
            .await
            .unwrap();
        assert!(out.content.contains("kernel/proc.c:1:"), "{}", out.content);
        assert!(!out.content.contains(".git"), "{}", out.content);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn no_hits_says_so() {
        let (ws, root) = workspace("none");
        std::fs::write(root.join("a.txt"), "hello\n").unwrap();
        let tool = SearchTextTool::new(ws);
        let out = tool
            .execute(
                &Context::root(),
                &run(serde_json::json!({"pattern": "missing"})),
            )
            .await
            .unwrap();
        assert!(out.content.contains("没有找到"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
