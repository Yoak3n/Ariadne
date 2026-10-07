//! 内置 agent 画像：不同能力的现成组装件。
//!
//! 每个函数返回一个 [`AgentProfile`]（提示词段 + 工具子集 + 角色标签），
//! 调用方再补 `.model(...)` 与 [`crate::profile::assemble`] 建 root 创建 agent。
//!
//! 分组原则：**能力 = 工具子集**。角色标签进 `ToolRun.caller.role`，工具层可据此审计。

use crate::profile::AgentProfile;
use crate::toolbox::Toolbox;

/// 文件 agent：读写 / 列目录 / glob。
pub fn file_agent(toolbox: &Toolbox, session_id: impl Into<String>) -> AgentProfile {
    build(
        "file",
        session_id,
        "你是文件操作 agent：用 read_file / write_file / list_dir / glob 处理工作区文件。\
         只依据读到的内容作答，不要臆测文件内容。",
        toolbox.fs(),
    )
}

/// 网络 agent：抓单页 + 同域爬取。
pub fn web_agent(toolbox: &Toolbox, session_id: impl Into<String>) -> AgentProfile {
    build(
        "web",
        session_id,
        "你是网络检索 agent：用 fetch_url 抓单页、crawl 同域多页；\
         汇报时给出 URL 出处，注明抓取失败或内容截断。",
        toolbox.web(),
    )
}

/// 研究 agent：网络检索 + 文件读写（把结论落到工作区）。
pub fn research_agent(toolbox: &Toolbox, session_id: impl Into<String>) -> AgentProfile {
    let mut tools = toolbox.web();
    tools.extend(
        toolbox
            .fs()
            .into_iter()
            .filter(|tool| matches!(tool.name(), "read_file" | "write_file")),
    );
    build(
        "research",
        session_id,
        "你是研究 agent：先抓取资料，再把核实的结论写入工作区文件；\
         每条结论标注来源 URL，证据不足时明确说不知道。",
        tools,
    )
}

/// 全能力 agent：文件 + 网络。
pub fn full_agent(toolbox: &Toolbox, session_id: impl Into<String>) -> AgentProfile {
    build(
        "full",
        session_id,
        "你是通用 agent：可读写工作区文件，也可抓取网络资料；\
         先读后写，改动前说明意图，汇报时区分事实与推断。",
        toolbox.all(),
    )
}

/// 组装修剪：统一的 persona 段 + 工具挂载。
fn build(
    role: &str,
    session_id: impl Into<String>,
    persona: &str,
    tools: Vec<std::sync::Arc<dyn cos::tools::Tool>>,
) -> AgentProfile {
    let mut profile = AgentProfile::new(role, session_id).section("persona", persona);
    for tool in tools {
        profile = profile.tool(tool);
    }
    profile
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::fs::Workspace;

    fn toolbox() -> Toolbox {
        Toolbox::new(Workspace::new(std::env::temp_dir()))
    }

    fn names(profile: &AgentProfile) -> Vec<&'static str> {
        profile.tools.iter().map(|tool| tool.name()).collect()
    }

    #[test]
    fn file_agent_gets_only_fs_tools() {
        let profile = file_agent(&toolbox(), "f-1");
        assert_eq!(profile.role, "file");
        assert_eq!(
            names(&profile),
            vec!["read_file", "write_file", "list_dir", "glob"]
        );
    }

    #[test]
    fn research_agent_combines_web_and_file() {
        let profile = research_agent(&toolbox(), "r-1");
        assert_eq!(
            names(&profile),
            vec!["fetch_url", "crawl", "read_file", "write_file"]
        );
    }

    #[test]
    fn full_agent_has_everything() {
        assert_eq!(full_agent(&toolbox(), "a-1").tools.len(), 6);
    }
}
