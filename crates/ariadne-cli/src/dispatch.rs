//! CLI 子命令的**分派**：解析参数 → 交给同目录各职责文件。
//!
//! 只有这一处认识「命令名 → 实现函数」的映射，所以加子命令只需改这里加一行。

use clap::Parser;

use super::args::{Cli, Commands};
use super::{branch, calibrate, chat, check, eval, generate, import_graph, inspect};

/// 入口：解析参数并分派。
pub(crate) async fn run() -> Result<(), cos::AppError> {
    match Cli::parse().command {
        Commands::Generate(args) => generate::run(args).await,
        Commands::Import(args) => import_graph::run(args),
        Commands::Chat(args) => chat::run(args).await,
        Commands::Check(args) => check::run(args).await,
        Commands::Calibrate(args) => calibrate::run(args),
        Commands::Branch(args) => branch::run(args),
        Commands::Inspect(args) => inspect::run(args),
        Commands::Eval(args) => eval::run(args).await,
    }
}
