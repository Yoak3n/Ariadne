//! 线① 的一次运行参数（CLI 只负责把 clap 结构映射成它）。
//!
//! 从 `run.rs` 拆出：主流程文件已经接近 500 行硬限，参数形状是稳定的外围契约，
//! 与阶段循环不属于同一职责。

use std::sync::Arc;

use ariadne_agent::domain::AskSink;

use super::budget::Budget;
use super::references::ReferenceInput;

/// 线① 的一次运行参数。
pub struct Params {
    /// 用户的学习需求提示词（**不是领域名**；课程名由 agent 在消歧阶段推断）。
    pub domain: String,
    /// 直接指定领域行 id（种子图 / 续跑 / 补齐用；空 = 按 `domain` + `resume` 解析）。
    pub domain_id: Option<String>,
    /// 澄清后的学习需求（`submit_learning_brief` 的 Markdown；注入各阶段任务消息）。
    pub brief: Option<String>,
    /// 提问通道（桌面端把 `ask_user` 画成卡；空 = 不挂该工具，批处理行为不变）。
    pub ask: Option<Arc<dyn AskSink>>,
    /// 真跑：接真实 LLM；缺省为骨架模式（只走事件流）。
    pub live: bool,
    /// 断点续跑：复用同名领域的最新状态（中断后重跑用；已完成步不重做）。
    pub resume: bool,
    /// 重新规划：已有计划也重跑 Plan（补齐新材料时用；Build 仍按已有节点跳过）。
    pub regrow: bool,
    /// 学习状态库路径（缺省 `<work_dir>/state.db`——一个库装多个领域，领域在库内分行）。
    pub db: Option<String>,
    /// 三上限（P4 预算熔断；到顶交付部分框架 + 未覆盖清单）。
    pub budget: Budget,
    /// 产物目录（会话 / 研究笔记 / 缺省库；CLI 缺省 `runs`，桌面端传应用数据目录）。
    pub work_dir: Option<String>,
    /// 是否挂 `spawn_research` 子探测（false = 单 agent 基线；评测对照用）。
    pub fanout: bool,
    /// 用户主动传入的参考资料（文件 / URL / 粘贴文本；先解析再生成）。
    pub references: Vec<ReferenceInput>,
    /// 课程目录（源码 / 实验用；空 = 没有课程目录，沿用旧的工作区布局）。
    pub course_dir: Option<std::path::PathBuf>,
    /// 取消标志（桌面端「停止」用；置位后当前轮与在途工具被协作打断）。
    pub cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// LLM 设置来源（原样交给 `LlmSettings::resolve`）。
    pub llm: crate::run::LlmArgs,
}
