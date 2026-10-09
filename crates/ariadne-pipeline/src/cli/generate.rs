//! `generate`：**CLI 只做参数适配**——clap 结构 → 线① 的运行参数。
//!
//! 阶段编排（阶段表、提示词段切换、落库、收尾）在线① 领域模块
//! [`crate::research`]：本文件不含阶段循环、不含业务分支。
//! 加一个阶段改 `research/stages.rs`，这里不用动。

use super::GenerateArgs;
use crate::calibration::Calibration;
use crate::research::{self, LlmArgs, Params};

/// 把 CLI 参数映射成线① 的运行参数并跑一次。
pub(super) async fn run(args: GenerateArgs) -> Result<(), cos::AppError> {
    let GenerateArgs {
        domain,
        live,
        resume,
        llm_api_key,
        llm_base_url,
        llm_model,
        llm_config,
        db,
        purpose,
        level,
        budget,
    } = args;

    research::run(Params {
        domain,
        live,
        resume,
        db,
        calibration: Calibration::from_parts(purpose, level, budget),
        llm: LlmArgs {
            config: llm_config,
            api_key: llm_api_key,
            base_url: llm_base_url,
            model: llm_model,
        },
    })
    .await
}
