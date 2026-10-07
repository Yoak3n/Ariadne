//! 能力层（`ariadne-agent`）的桌面端只读面：列出了哪些现成 agent 画像。
//!
//! 不碰 Tauri 句柄——纯数据整理，所以能直接 `cargo test`。

use serde::Serialize;

/// 一条画像（与前端 `types.ts` 的 `AgentProfileInfo` 对齐）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AgentProfileInfo {
    /// 画像名（也是角色标签，进 `ToolRun.caller.role`）。
    pub name: String,
    /// 一句话能力说明。
    pub summary: String,
    /// 该画像挂的工具名（能力 = 工具子集，列出来才看得见差别）。
    pub tools: Vec<String>,
}

/// 列出能力层内置的全部 agent 画像及其工具面。
///
/// 工具名要经 `Toolbox` 实际构造一次才知道——**不硬编码**，
/// 否则画像改了这里不会跟着变（这正是「组装不同能力的 agent」要能看见的东西）。
pub fn agent_profiles() -> Vec<AgentProfileInfo> {
    let toolbox = ariadne_pipeline::agent::toolbox(std::env::temp_dir());
    ariadne_pipeline::agent::profiles::CATALOG
        .iter()
        .map(|entry| {
            let profile = (entry.build)(&toolbox, "catalog-probe".to_string());
            AgentProfileInfo {
                name: entry.name.to_string(),
                summary: entry.summary.to_string(),
                tools: profile
                    .tools
                    .iter()
                    .map(|tool| tool.name().to_string())
                    .collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_builtin_profile_with_its_tools() {
        let profiles = agent_profiles();
        let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["file", "web", "research", "full"]);
        for profile in &profiles {
            assert!(!profile.summary.is_empty(), "{} 应有说明", profile.name);
            assert!(!profile.tools.is_empty(), "{} 应有工具", profile.name);
        }
    }

    /// 能力 = 工具子集：不同画像的工具面必须真的不同，否则这个列表没意义。
    #[test]
    fn profiles_differ_by_tool_subset() {
        let profiles = agent_profiles();
        let file = profiles.iter().find(|p| p.name == "file").unwrap();
        let web = profiles.iter().find(|p| p.name == "web").unwrap();
        let full = profiles.iter().find(|p| p.name == "full").unwrap();
        assert!(file
            .tools
            .iter()
            .all(|t| t.ends_with("_file") || t == "list_dir" || t == "glob"));
        assert!(web.tools.iter().all(|t| t == "fetch_url" || t == "crawl"));
        assert!(full.tools.len() > file.tools.len());
        assert_ne!(file.tools, web.tools);
    }
}
