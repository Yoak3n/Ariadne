//! `write_file`：写入工作区内的文本文件（自动建父目录）。
//!
//! 命名规则（**生成端 enforce**，与消歧任务消息的声明配套）：LLM 写的文件名一律
//! ASCII 小写字母/数字与 `-` `_` `.`（如 `notes-event-loop.md`），不收空格/中文/
//! 大写——不合规则的写盘直接拒收并附规则。目录段不受此限（由编排层 slug 化产生）；
//! 本校验是**生成端规则**，`run::slugify_domain` 的 slug 化是领域派生路径的兜底。

use std::path::Path;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::paths::{tool_error, Naming, Workspace};

/// LLM 写的**文件名段**允许的字符集（ASCII 小写字母/数字 + `-` `_` `.`）。
fn note_file_name_ok(name: &str) -> bool {
    !name.contains("..")
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

/// 校验 LLM 生成的文件名段；违规返回说明（含规则原文，模型看得懂怎么改）。
fn check_note_file_name(path: &Path) -> Result<(), String> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err(format!("文件名非法：{}", path.display()));
    };
    if note_file_name_ok(name) {
        return Ok(());
    }
    Err(format!(
        "文件名「{name}」不合命名规则：只允许 ASCII 小写字母/数字与 - _ .（如 \
         notes-event-loop.md），不收空格、中文、大写——请换一个合规文件名重写。"
    ))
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
        "把文本写入工作区内的文件，自动创建父目录（覆盖已有内容）。"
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
            if ws.naming() == Naming::AsciiNotes {
                if let Err(error) = check_note_file_name(&path) {
                    return Ok(tool_error("write_file", "BAD_NAME", error));
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conforming_names_pass() {
        assert!(check_note_file_name(Path::new("/ws/notes-event-loop.md")).is_ok());
        assert!(check_note_file_name(Path::new("/ws/disambiguation.md")).is_ok());
        assert!(check_note_file_name(Path::new("/ws/scripts/echo_v1.py")).is_ok());
    }

    #[test]
    fn weird_names_are_rejected_with_the_rule() {
        for bad in ["消歧.md", "My Notes.md", "Notes.md", "a..b.md"] {
            let error = check_note_file_name(Path::new(&format!("/ws/{bad}"))).unwrap_err();
            assert!(error.contains("命名规则"), "{bad}: {error}");
        }
    }
}
