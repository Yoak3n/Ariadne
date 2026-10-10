//! `ariadne` CLI：交付适配层——参数解析（clap）与分派，编排都在 `ariadne-pipeline`。

mod args;
mod branch;
mod calibrate;
mod chat;
mod check;
mod dispatch;
mod eval;
mod generate;
mod import_graph;
mod inspect;

pub use args::*;

#[tokio::main]
async fn main() -> Result<(), cos::AppError> {
    dispatch::run().await
}
