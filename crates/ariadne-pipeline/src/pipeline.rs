//! 五阶段流水线：消歧 → 校准 → 检索 → 构建 → 交付。
//!
//! 阶段输出 = **结构化事件**（JSON Lines），不是 token 流水账（总体设计 5.3"可见的过程"）。

use serde::Serialize;

/// 五个阶段（数组序 = 管线序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// 消歧：读领域名、查现状、三类问题（同名不同义 / 大小 / 重点）。
    Disambiguate,
    /// 校准：3–5 道选择题（用途 / 基础 / 时间预算）。
    Calibrate,
    /// 检索：目录级 + 参考两级来源。
    Retrieve,
    /// 构建：骨架 → 叶子 → 边 → 术语表 → 路径。
    Build,
    /// 交付：全景图 + 术语表 + 路径 + 建议下一步。
    Deliver,
}

impl Stage {
    /// 全部阶段（管线序）。
    pub const ALL: [Stage; 5] = [
        Stage::Disambiguate,
        Stage::Calibrate,
        Stage::Retrieve,
        Stage::Build,
        Stage::Deliver,
    ];

    /// 阶段标识（事件 / 日志 / 提示词分段定位用）。
    pub fn id(&self) -> &'static str {
        match self {
            Stage::Disambiguate => "disambiguate",
            Stage::Calibrate => "calibrate",
            Stage::Retrieve => "retrieve",
            Stage::Build => "build",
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
