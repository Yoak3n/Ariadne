//! 工作台的状态词表与纯投影（不碰 gpui / IO）。
//!
//! 阶段：入口 → 澄清 → 生成 → 复核。视图负责把事件映射到它；这里只放能被单测
//! 的纯判断（当前该显示哪一屏、阶段名、聊天条目的角色）。

use ariadne_pipeline::run::Stage;

/// 工作台当前屏。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// 还没开始：选目标 / 搭框架。
    Intake,
    /// 澄清聊天。
    Grill,
    /// 批量生成 / 补齐在跑。
    Running,
    /// 有框架/规格，复核与继续补齐。
    Review,
}

/// 入口模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntakeMode {
    /// 只给学习目标。
    Goal,
    /// 已有部分框架（手搭 / 导入）。
    Framework,
}

/// 阶段状态点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageStatus {
    Pending,
    Running,
    Done,
}

impl StageStatus {
    /// 字符点（列表渲染用）。
    pub fn dot(self) -> &'static str {
        match self {
            Self::Pending => "○",
            Self::Running => "●",
            Self::Done => "✓",
        }
    }
}

/// 聊天条目角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    System,
}

/// 一条聊天记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatEntry {
    pub role: ChatRole,
    pub text: String,
}

impl ChatEntry {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: ChatRole::User,
            text: text.into(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: ChatRole::Assistant,
            text: text.into(),
        }
    }

    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: ChatRole::System,
            text: text.into(),
        }
    }
}

/// 把 `grill.md` 里 `## 用户` / `## 助手` 两段解析成聊天条目。
pub fn parse_transcript(markdown: &str) -> Vec<ChatEntry> {
    let mut out = Vec::new();
    let mut role: Option<ChatRole> = None;
    let mut buffer = String::new();
    for line in markdown.lines() {
        match line.trim() {
            "## 用户" => {
                flush_entry(&mut out, role, &mut buffer);
                role = Some(ChatRole::User);
            }
            "## 助手" => {
                flush_entry(&mut out, role, &mut buffer);
                role = Some(ChatRole::Assistant);
            }
            _ => {
                if role.is_some() {
                    buffer.push_str(line);
                    buffer.push('\n');
                }
            }
        }
    }
    flush_entry(&mut out, role, &mut buffer);
    out
}

fn flush_entry(out: &mut Vec<ChatEntry>, role: Option<ChatRole>, buffer: &mut String) {
    let text = buffer.trim();
    if let Some(role) = role {
        if !text.is_empty() {
            out.push(ChatEntry {
                role,
                text: text.to_string(),
            });
        }
    }
    buffer.clear();
}

/// 打开一门课程时该进哪一屏。
///
/// 有 live 节点 → 复核；有澄清记录但没节点 → 框架/澄清入口；否则入口。
pub fn phase_for(has_nodes: bool, has_draft: bool, has_grill: bool) -> Phase {
    if has_nodes {
        Phase::Review
    } else if has_draft || has_grill {
        Phase::Grill
    } else {
        Phase::Intake
    }
}

/// 第一个正在跑的阶段（阶段点里最多一个 Running）。
pub fn running_stage(stages: &[StageStatus]) -> Option<Stage> {
    stages
        .iter()
        .position(|status| *status == StageStatus::Running)
        .and_then(|index| Stage::ALL.get(index).copied())
}

/// 阶段中文名（呈现名在这层）。
pub fn stage_label(stage: Stage) -> &'static str {
    match stage {
        Stage::Disambiguate => "澄清",
        Stage::Plan => "研究计划",
        Stage::Investigate => "搜集资料",
        Stage::Build => "搭建框架",
        Stage::Spec => "分章规格",
        Stage::Deliver => "交付",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_prefers_review_then_draft_then_grill() {
        assert_eq!(phase_for(true, true, true), Phase::Review);
        assert_eq!(phase_for(false, true, false), Phase::Grill);
        assert_eq!(phase_for(false, false, true), Phase::Grill);
        assert_eq!(phase_for(false, false, false), Phase::Intake);
    }

    #[test]
    fn transcript_parses_roles_and_ignores_preamble() {
        let md = "# 旧记录\n\n## 用户\n起点是零基础\n\n## 助手\n好的，先问一个问题。\n";
        let entries = parse_transcript(md);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].role, ChatRole::User);
        assert!(entries[0].text.contains("零基础"));
        assert_eq!(entries[1].role, ChatRole::Assistant);
    }

    #[test]
    fn running_stage_finds_the_first_active_stage() {
        let mut stages = [StageStatus::Pending; Stage::ALL.len()];
        assert_eq!(running_stage(&stages), None);
        stages[2] = StageStatus::Running;
        assert_eq!(running_stage(&stages), Some(Stage::ALL[2]));
    }

    #[test]
    fn stage_labels_are_stable() {
        for stage in Stage::ALL {
            assert!(!stage_label(stage).is_empty());
        }
    }
}
