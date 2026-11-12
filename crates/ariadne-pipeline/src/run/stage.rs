//! 线① 的**流程词表**：六个阶段（数组序 = 管线序）。
//!
//! 「检索执行」是**有界循环**（逐条处理研究计划里的 step，见 `research/investigate.rs`）；
//! 其余阶段一趟一轮。阶段输出 = **结构化事件**（[`super::PipelineEvent`]）。
//!
//! 住在这里而不是 `research/`：`prompts/` 也要它（阶段 → 段集合），
//! 而 `research/` 已经依赖 `prompts/`——放那边就成环了。

use serde::Serialize;

/// 六个阶段（数组序 = 管线序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// 消歧：读领域名、查现状、三类问题（同名不同义 / 大小 / 重点）。
    Disambiguate,
    /// 研究计划：覆盖型子问题列表（P2 计划即状态，落 research_plan / research_step）。
    Plan,
    /// 检索执行：有界循环——取第一个未完成 step 逐条检索 / 抓取 / 收尾。
    Investigate,
    /// 构建：骨架 → 叶子 → 边 → 术语表 → 路径。
    Build,
    /// 分章规格：为每个节点产出写作阶段的输入（P3；与图谱同形/有序/层级分明）。
    Spec,
    /// 交付：全景图 + 术语表 + 路径 + 建议下一步（含未覆盖区域清单）。
    Deliver,
}

impl Stage {
    /// 全部阶段（管线序）。
    pub const ALL: [Stage; 6] = [
        Stage::Disambiguate,
        Stage::Plan,
        Stage::Investigate,
        Stage::Build,
        Stage::Spec,
        Stage::Deliver,
    ];

    /// 阶段标识（事件 / 日志 / 提示词分段定位用）。
    pub fn id(&self) -> &'static str {
        match self {
            Stage::Disambiguate => "disambiguate",
            Stage::Plan => "plan",
            Stage::Investigate => "investigate",
            Stage::Build => "build",
            Stage::Spec => "spec",
            Stage::Deliver => "deliver",
        }
    }

    /// 合成阶段（规格 / 交付）：图谱建好后必须跑完，不受预算硬门限制。
    ///
    /// 否则墙钟一到就把 spec 跳过，课程没有分章规格、教学线开不了讲——
    /// 比多跑十分钟更糟。真正的防挂死靠模型空闲超时 + 检索步数上限。
    pub fn is_synthesis(&self) -> bool {
        matches!(self, Stage::Spec | Stage::Deliver)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesis_stages_are_spec_and_deliver() {
        assert!(Stage::Spec.is_synthesis());
        assert!(Stage::Deliver.is_synthesis());
        assert!(!Stage::Investigate.is_synthesis());
        assert!(!Stage::Build.is_synthesis());
    }
}
