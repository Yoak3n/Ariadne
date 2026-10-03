//! 费曼检查（线③）的桌面端入口：把「库路径 + 事实源路径」定好，转调管线 crate。
//!
//! 不碰 Tauri 句柄——要路径就收 `&Path`，所以能直接 `cargo test`。

use std::path::Path;

use ariadne_pipeline::check::{check_turn, CheckReport, CheckRequest};
use ariadne_pipeline::llm::LlmSettings;

use crate::config::paths::check_log_path;

/// 跑一次费曼检查：读邻域 → 一轮 → 判定落库 → 回报告。
///
/// `node` 可以是节点行 id 或节点原名（管线侧先按 id 再按标签解析）。
pub async fn check(
    db_path: &Path,
    domain: &str,
    node: &str,
    explanation: &str,
    llm: LlmSettings,
) -> Result<CheckReport, String> {
    check_turn(CheckRequest {
        domain: domain.to_string(),
        db_path: db_path.to_path_buf(),
        log_path: check_log_path(db_path, domain),
        node: node.to_string(),
        explanation: explanation.to_string(),
        llm,
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 门槛与路径解析都不需要 LLM：库/领域不存在时要在打开阶段就报错，
    /// 而不是跑完一轮才失败。
    #[tokio::test]
    async fn missing_domain_fails_before_any_llm_call() {
        let dir = std::env::temp_dir().join(format!("ariadne-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");

        // 空库（没有任何领域）：应当直接报「状态库里没有领域」，不碰网络。
        let llm = LlmSettings {
            base_url: "http://127.0.0.1:1".into(),
            model: "unused".into(),
            api_key: "unused".into(),
        };
        let err = check(&path, "Python", "函数", "我的复述", llm)
            .await
            .unwrap_err();
        assert!(err.contains("没有领域"), "{err}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
