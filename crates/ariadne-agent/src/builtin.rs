//! 内置 agent 画像：不同能力的现成组装件。
//!
//! 每个函数返回一个 [`AgentProfile`]（提示词段 + 工具子集 + 角色标签），
//! 调用方再补 `.model(...)` 与 [`crate::profile::assemble`] 建 root 创建 agent。
//!
//! 分组原则：**能力 = 工具子集**。角色标签进 `ToolRun.caller.role`，工具层可据此审计。
//!
//! 除逐个构造函数外，还有一张 [`CATALOG`] 目录：宿主（CLI / 桌面端）可以按名字
//! 枚举与按需取用，不必把画像名单硬编码在调用方。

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

/// 画像目录里的一条：名字 + 一句话能力说明 + 构造入口。
///
/// `describe` 是给人和 UI 看的，`build` 是给装配用的——两者绑在一起，
/// 加画像只要往 [`CATALOG`] 里加一行。
pub struct BuiltinProfile {
    /// 画像名（角色标签，进 `ToolRun.caller.role`）。
    pub name: &'static str,
    /// 一句话能力说明（人读；桌面端「可用 agent」列表直接用）。
    pub summary: &'static str,
    /// 构造入口。
    pub build: fn(&Toolbox, String) -> AgentProfile,
}

/// 内置画像目录（宿主可枚举）。
pub const CATALOG: [BuiltinProfile; 4] = [
    BuiltinProfile {
        name: "file",
        summary: "文件操作：读 / 写 / 列目录 / glob",
        build: file_agent,
    },
    BuiltinProfile {
        name: "web",
        summary: "网络检索：抓单页 / 同域爬取",
        build: web_agent,
    },
    BuiltinProfile {
        name: "research",
        summary: "研究：先抓资料，把结论落到工作区文件",
        build: research_agent,
    },
    BuiltinProfile {
        name: "full",
        summary: "通用：文件 + 网络全能力",
        build: full_agent,
    },
];

/// 按名字取画像。名字不在目录里返回 `None`（调用方决定报错还是回退）。
pub fn by_name(
    name: &str,
    toolbox: &Toolbox,
    session_id: impl Into<String>,
) -> Option<AgentProfile> {
    let session_id = session_id.into();
    CATALOG
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| (entry.build)(toolbox, session_id))
}

/// 目录里的全部画像名。
pub fn names() -> Vec<&'static str> {
    CATALOG.iter().map(|entry| entry.name).collect()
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

    fn tool_names(profile: &AgentProfile) -> Vec<&'static str> {
        profile.tools.iter().map(|tool| tool.name()).collect()
    }

    #[test]
    fn file_agent_gets_only_fs_tools() {
        let profile = file_agent(&toolbox(), "f-1");
        assert_eq!(profile.role, "file");
        assert_eq!(
            tool_names(&profile),
            vec!["read_file", "write_file", "list_dir", "glob"]
        );
    }

    #[test]
    fn research_agent_combines_web_and_file() {
        let profile = research_agent(&toolbox(), "r-1");
        assert_eq!(
            tool_names(&profile),
            vec!["fetch_url", "crawl", "read_file", "write_file"]
        );
    }

    #[test]
    fn full_agent_has_everything() {
        assert_eq!(full_agent(&toolbox(), "a-1").tools.len(), 6);
    }

    /// 目录与各构造函数必须一一对应——否则 UI 上列出来的名字点不动。
    #[test]
    fn catalog_matches_the_constructors() {
        assert_eq!(names(), vec!["file", "web", "research", "full"]);
        for entry in CATALOG {
            let profile = (entry.build)(&toolbox(), "s-1".to_string());
            assert_eq!(
                profile.role, entry.name,
                "目录里的 name 与画像 role 必须一致（角色进 ToolRun.caller.role）"
            );
            assert!(!profile.tools.is_empty(), "{} 应有工具", entry.name);
            assert!(!entry.summary.is_empty(), "{} 应有说明", entry.name);
        }
    }

    #[test]
    fn by_name_resolves_and_misses_cleanly() {
        assert!(by_name("research", &toolbox(), "x".to_string()).is_some());
        assert!(by_name("不存在的画像", &toolbox(), "x".to_string()).is_none());
    }
}
