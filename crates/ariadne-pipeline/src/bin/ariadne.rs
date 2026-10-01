//! `ariadne` CLI 入口（薄壳：解析与分派都在 `ariadne_pipeline::cli`）。

#[tokio::main]
async fn main() -> Result<(), cos::AppError> {
    ariadne_pipeline::cli::run().await
}
