//! `eval`：**CLI 只做参数适配**——clap 结构 → 评测运行参数（编排在 [`ariadne_pipeline::eval`]）。

use super::EvalArgs;
use ariadne_pipeline::eval::{self, EvalParams};
use ariadne_pipeline::research::LlmArgs;

/// 把 CLI 参数映射成评测参数并跑一批。
pub(super) async fn run(args: EvalArgs) -> Result<(), cos::AppError> {
    let EvalArgs {
        set,
        out,
        limit,
        no_fanout,
        grade,
        baseline,
        llm_api_key,
        llm_base_url,
        llm_model,
        llm_config,
    } = args;
    eval::run(EvalParams {
        set,
        out,
        limit,
        no_fanout,
        grade,
        baseline,
        llm: LlmArgs {
            config: llm_config,
            api_key: llm_api_key,
            base_url: llm_base_url,
            model: llm_model,
        },
    })
    .await
}
