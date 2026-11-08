//! 路径围栏与小件：工作区根解析 + 词法规范化 + 模型可见错误 + 行号渲染。

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use cos::session::ToolError;
use cos::tools::ToolOutcome;

/// 工作区写入命名策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    /// 生成线笔记：只允许 ASCII 小写/数字与 `-` `_` `.`（见 `write.rs`）。
    AsciiNotes,
    /// 课程目录：自由命名（`Makefile`、`kernel/proc.c` 这类要能写）。
    Free,
}

/// 工作区根：文件工具的路径围栏。
#[derive(Clone)]
pub struct Workspace {
    root: Arc<PathBuf>,
    naming: Naming,
}

impl Workspace {
    /// 以 `root` 建工作区；能 canonicalize 就 canonicalize（消除符号链接/相对前缀）。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let root = root.canonicalize().unwrap_or(root);
        Self {
            root: Arc::new(root),
            naming: Naming::AsciiNotes,
        }
    }

    /// 课程目录用：同一个围栏，但写入文件名不受生成线笔记规则限制。
    pub fn new_free(root: impl Into<PathBuf>) -> Self {
        let mut ws = Self::new(root);
        ws.naming = Naming::Free;
        ws
    }

    /// 根目录。
    pub fn root(&self) -> &Path {
        self.root.as_path()
    }

    /// 写入命名策略。
    pub fn naming(&self) -> Naming {
        self.naming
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
pub(super) fn tool_error(
    tool: &'static str,
    code: &str,
    message: impl Into<String>,
) -> ToolOutcome {
    let message = message.into();
    ToolOutcome::error(
        message,
        ToolError {
            name: tool.into(),
            code: code.into(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ariadne-fs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        root
    }

    #[test]
    fn resolve_rejects_escape() {
        let root = temp_root("escape");
        let ws = Workspace::new(&root);
        assert!(ws.resolve("../outside").is_err());
        assert!(ws.resolve("sub/../../outside").is_err());
        assert_eq!(ws.resolve("sub/a.txt").unwrap(), root.join("sub/a.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
