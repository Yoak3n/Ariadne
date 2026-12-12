//! 通用工具集：文件系统 / 联网（抓取 + 正文抽取 + 检索）/ 说明包装。
//!
//! 一个能力一个目录：[`fs`]（工作区围栏内的文件工具）、[`web`]（抓取与检索）
//! 与 [`shell`]（课程目录内的命令 + 审批）；[`narrated`] 给工具加一句给人看的 `note`。

pub mod fs;
pub mod narrated;
pub mod shell;
pub mod web;
