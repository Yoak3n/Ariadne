//! 线①（生成线）：把「一次生成」拆成**可声明**的阶段编排。
//!
//! 与 [`crate::check`]、[`crate::chat`] 平级——**编排属于领域层，`cli/` 只做参数适配**。
//! 目录即材料清单：
//!
//! | 文件 | 是什么材料 |
//! |---|---|
//! | [`stages`] | **编排单点**：阶段表（阶段 → 产出去处）+ 阶段提示词段应用 |
//! | [`run`] | 主流程：装配 → 骨架 \| 六阶段 → 落库 → 收尾报告 |
//! | [`resume`] | 断点续跑的路由：领域行解析 / 会话续载 / 阶段跳过判据 |
//! | [`turn`] | 单阶段一轮：空正文兜底 + 阶段行为信号 |
//! | [`plan`] | 计划阶段出口：`submit_plan` 收集 → 研究计划落库（P2） |
//! | [`investigate`] | 检索执行有界循环：取第一个未完成 step 逐条收尾（P2） |
//! | [`build`] | 图谱 JSON → 工具层校验 → 落库 + 轮末 flush |
//! | [`task`] | 每阶段的任务消息（提示词是数据，任务消息层在这里） |
//! | [`spec`] | 分章规格阶段：图依赖校验（同形/有序/层级分明）+ 幂等落库（P3） |
//! | [`fanout`] | coverage 型子探测的受控派发（P5 切片一；scope 父子接线在此真实发生） |
//!
//! 提示词文本不在这个 crate 目录结构里另存一份：段文件在
//! `crates/ariadne-pipeline/prompts/`（生成线各段在 `prompts/research/`），
//! 由 [`crate::prompts`] 编译期内嵌、`prompts/manifest.toml` 登记。

mod budget;
mod build;
mod fanout;
mod investigate;
mod plan;
mod resume;
mod run;
mod settle;
mod spec;
mod stages;
mod task;
mod turn;

#[cfg(test)]
mod fanout_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod spec_tests;
#[cfg(test)]
mod tests;

pub use budget::Budget;
pub use run::{run, Params};
