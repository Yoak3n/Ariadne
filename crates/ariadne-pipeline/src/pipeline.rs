//! 七阶段流水线：消歧 → 校准 → 研究计划 → 检索执行 → 构建 → 分章规格 → 交付。
//!
//! 「检索执行」是**有界循环**（逐条处理研究计划里的 step，见 `research/investigate.rs`）；
//! 其余阶段一趟一轮。阶段输出 = **结构化事件**（JSON Lines），不是 token 流水账。

use serde::Serialize;

/// 七个阶段（数组序 = 管线序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// 消歧：读领域名、查现状、三类问题（同名不同义 / 大小 / 重点）。
    Disambiguate,
    /// 校准：3–5 道选择题（用途 / 基础 / 时间预算）。
    Calibrate,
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
    pub const ALL: [Stage; 7] = [
        Stage::Disambiguate,
        Stage::Calibrate,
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
            Stage::Calibrate => "calibrate",
            Stage::Plan => "plan",
            Stage::Investigate => "investigate",
            Stage::Build => "build",
            Stage::Spec => "spec",
            Stage::Deliver => "deliver",
        }
    }
}

/// 结构化管线事件（stdout JSON Lines；UI 阶段消费同一事件流）。
#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum PipelineEvent {
    /// 阶段开始。
    StageStart {
        /// 阶段标识。
        stage: &'static str,
    },
    /// 阶段结束。
    StageEnd {
        /// 阶段标识。
        stage: &'static str,
    },
    /// 阶段内进展（如"发现源 X → 提取 12 概念"）。
    Note {
        /// 阶段标识（装配等管线外环节用 "assemble"）。
        stage: &'static str,
        /// 进展说明。
        message: String,
    },
}

impl PipelineEvent {
    /// 序列化为一行 JSON（stdout 消费格式）。
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).expect("管线事件可序列化")
    }
}
