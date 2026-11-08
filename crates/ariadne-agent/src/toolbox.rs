//! 工具集装配：把 [`Workspace`] / [`WebClient`] 变成可按能力挑选的工具清单。
//!
//! 这是「组装不同能力 agent」的选料台：画像（[`crate::profile`]）从工具箱取子集。
//! 工具是无状态句柄（内部共享 `Arc`），可被多个画像重复使用。

use std::sync::Arc;

use cos::tools::Tool;

use crate::tools::fs::{
    GlobTool, ListDirTool, ReadFileTool, SearchTextTool, Workspace, WriteFileTool,
};
use crate::tools::web::{CrawlTool, FetchUrlTool, WebClient};

/// 一个工作区 + 一个 HTTP 客户端，按类别产出工具。
#[derive(Clone)]
pub struct Toolbox {
    workspace: Workspace,
    web: WebClient,
}

impl Toolbox {
    /// 以工作区建工具箱（HTTP 客户端用缺省配置）。
    pub fn new(workspace: Workspace) -> Self {
        Self {
            workspace,
            web: WebClient::new(),
        }
    }

    /// 以工作区 + 指定 HTTP 客户端建工具箱（测试注入用）。
    pub fn with_web(workspace: Workspace, web: WebClient) -> Self {
        Self { workspace, web }
    }

    /// 工作区。
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// 共享 HTTP 客户端（领域工具 / 检索后端复用同一个连接池）。
    pub fn web_client(&self) -> &WebClient {
        &self.web
    }

    /// 文件系统工具：`read_file` / `write_file` / `search_text` / `list_dir` / `glob`。
    pub fn fs(&self) -> Vec<Arc<dyn Tool>> {
        vec![
            Arc::new(ReadFileTool::new(self.workspace.clone())),
            Arc::new(WriteFileTool::new(self.workspace.clone())),
            Arc::new(SearchTextTool::new(self.workspace.clone())),
            Arc::new(ListDirTool::new(self.workspace.clone())),
            Arc::new(GlobTool::new(self.workspace.clone())),
        ]
    }

    /// 只读文件工具：`read_file` / `search_text` / `list_dir` / `glob`（检查线用）。
    pub fn fs_read_only(&self) -> Vec<Arc<dyn Tool>> {
        vec![
            Arc::new(ReadFileTool::new(self.workspace.clone())),
            Arc::new(SearchTextTool::new(self.workspace.clone())),
            Arc::new(ListDirTool::new(self.workspace.clone())),
            Arc::new(GlobTool::new(self.workspace.clone())),
        ]
    }

    /// 网络工具：`fetch_url` / `crawl`。
    pub fn web(&self) -> Vec<Arc<dyn Tool>> {
        vec![
            Arc::new(FetchUrlTool::new(self.web.clone())),
            Arc::new(CrawlTool::new(self.web.clone())),
        ]
    }

    /// 全部工具：文件 + 网络。
    pub fn all(&self) -> Vec<Arc<dyn Tool>> {
        let mut tools = self.fs();
        tools.extend(self.web());
        tools
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toolbox() -> Toolbox {
        Toolbox::new(Workspace::new(std::env::temp_dir()))
    }

    #[test]
    fn categories_expose_expected_tools() {
        let toolbox = toolbox();
        let fs: Vec<_> = toolbox.fs().iter().map(|tool| tool.name()).collect();
        assert_eq!(
            fs,
            vec!["read_file", "write_file", "search_text", "list_dir", "glob"]
        );
        let read_only: Vec<_> = toolbox
            .fs_read_only()
            .iter()
            .map(|tool| tool.name())
            .collect();
        assert_eq!(
            read_only,
            vec!["read_file", "search_text", "list_dir", "glob"]
        );
        let web: Vec<_> = toolbox.web().iter().map(|tool| tool.name()).collect();
        assert_eq!(web, vec!["fetch_url", "crawl"]);
        assert_eq!(toolbox.all().len(), 7);
    }
}
