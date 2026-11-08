//! 文件系统工具：`read_file` / `write_file` / `list_dir` / `glob`。
//!
//! 所有路径都经 [`Workspace`] 解析并被约束在根目录内：`..` 逃逸与根外绝对路径直接拒绝。
//! 工具错误一律做成 `ToolOutcome::error`（模型可见），不 panic。
//!
//! 拆分：围栏与共用小件在 [`paths`]，四个工具各自一文件（read / write / list / glob）。

mod glob;
mod list;
mod paths;
mod read;
mod search;
mod write;

pub use glob::GlobTool;
pub use list::ListDirTool;
pub use paths::{Naming, Workspace};
pub use read::ReadFileTool;
pub use search::SearchTextTool;
pub use write::WriteFileTool;
