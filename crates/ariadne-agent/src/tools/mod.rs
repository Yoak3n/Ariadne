//! 通用工具集：文件系统 / 联网（抓取 + 正文抽取 + 检索）。每个工具都实现 `cos::tools::Tool`。
//!
//! 一个能力一个目录：[`fs`]（工作区围栏内的文件工具）、[`web`]（抓取与检索）
//! 与 [`shell`]（课程目录内的命令 + 审批）。

pub mod fs;
pub mod shell;
pub mod web;
