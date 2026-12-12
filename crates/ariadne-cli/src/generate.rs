//! `generate`：**CLI 只做参数适配**——clap 结构 → 线① 的运行参数。
//!
//! 阶段编排（阶段表、提示词段切换、落库、收尾）在线① 领域模块
//! [`ariadne_pipeline::research`]：本文件不含阶段循环、不含业务分支。
//! 加一个阶段改 `research/stages.rs`，这里不用动。

use super::GenerateArgs;
use ariadne_pipeline::research::{self, Budget, Params, ReferenceInput};
use ariadne_pipeline::run::LlmArgs;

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
        course_dir,
        textbook_index,
        max_steps,
        max_wall_secs,
        max_tokens,
        reference,
        reference_url,
        reference_text,
    } = args;

    let mut references: Vec<ReferenceInput> = reference
        .into_iter()
        .map(|path| ReferenceInput {
            kind: "file".to_string(),
            value: path,
            title: None,
            primary: false,
        })
        .chain(reference_url.into_iter().map(|url| ReferenceInput {
            kind: "url".to_string(),
            value: url,
            title: None,
            primary: false,
        }))
        .chain(reference_text.into_iter().map(|text| ReferenceInput {
            kind: "text".to_string(),
            value: text,
            title: None,
            primary: false,
        }))
        .collect();
    if let Some(index) = textbook_index {
        let Some(item) = references.get_mut(index) else {
            return Err(cos::AppError::Other(format!(
                "--textbook-index {index} 越界：参考资料共 {} 份（序号 0 起，按 file / url / text 顺序）",
                references.len()
            )));
        };
        item.primary = true;
    }

    let defaults = Budget::default();
    // CLI 与桌面端同根：产物目录默认应用数据目录，桌面端能直接打开 CLI 生成的课程。
    let work_dir = Some(ariadne_pipeline::run::app_data_dir().display().to_string());
    research::run(Params {
        domain,
        domain_id: None,
        brief: None,
        ask: None,
        live,
        resume,
        regrow: false,
        db,
        budget: Budget {
            max_steps: max_steps.unwrap_or(defaults.max_steps),
            max_wall_secs: max_wall_secs.unwrap_or(defaults.max_wall_secs),
            max_tokens: max_tokens.unwrap_or(defaults.max_tokens),
        },
        work_dir,
        fanout: !no_fanout,
        references,
        course_dir: course_dir.map(std::path::PathBuf::from),
        cancel: None,
        llm: LlmArgs {
            config: llm_config,
            api_key: llm_api_key,
            base_url: llm_base_url,
            model: llm_model,
        },
    })
    .await
}
