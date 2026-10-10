//! `generate`：**CLI 只做参数适配**——clap 结构 → 线① 的运行参数。
//!
//! 阶段编排（阶段表、提示词段切换、落库、收尾）在线① 领域模块
//! [`ariadne_pipeline::research`]：本文件不含阶段循环、不含业务分支。
//! 加一个阶段改 `research/stages.rs`，这里不用动。

use super::GenerateArgs;
use ariadne_pipeline::calibration::Calibration;
use ariadne_pipeline::llm::LlmArgs;
use ariadne_pipeline::research::{self, Budget, Params};

/// 把 CLI 参数映射成线① 的运行参数并跑一次。
pub(super) async fn run(args: GenerateArgs) -> Result<(), cos::AppError> {
    let GenerateArgs {
        domain,
        live,
        resume,
        no_fanout,
        llm_api_key,
        llm_base_url,
        llm_model,
        llm_config,
        db,
        max_steps,
        max_wall_secs,
        max_tokens,
        purpose,
        level,
        budget,
    } = args;

    let defaults = Budget::default();
    research::run(Params {
        domain,
        live,
        resume,
        db,
        budget: Budget {
            max_steps: max_steps.unwrap_or(defaults.max_steps),
            max_wall_secs: max_wall_secs.unwrap_or(defaults.max_wall_secs),
            max_tokens: max_tokens.unwrap_or(defaults.max_tokens),
        },
        work_dir: None,
        fanout: !no_fanout,
        cancel: None,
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
