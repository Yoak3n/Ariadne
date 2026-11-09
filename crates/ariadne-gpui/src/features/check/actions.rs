//! 线③ 动作执行：一次费曼检查在独立线程 + tokio 单线程 runtime 里跑，
//! 与线②同一桥接形态（tokio 未来不上 gpui 执行器）。判定落库在管线侧完成。

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use ariadne_pipeline::check::{check_turn, CheckReport, CheckRequest};

use crate::store;

/// 上屏事件。
pub(crate) enum CheckEvent {
    /// 检查结束（判定已落库）；`Err` 为失败文案。
    Done(Result<CheckReport, String>),
}

/// 跑一次检查：`node` 传节点行 id 或原名（管线侧先按 id 再按标签解析）。
pub(crate) fn run_check(domain: &str, node: &str, explanation: &str, tx: Sender<CheckEvent>) {
    let domain = domain.to_string();
    let node = node.to_string();
    let explanation = explanation.to_string();
    let db_path: PathBuf = store::state_db_path();
    let log_path = store::check_log_path(&db_path, &domain);

    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                tx.send(CheckEvent::Done(Err(format!("起运行时失败: {e}"))))
                    .ok();
                return;
            }
        };
        let result = runtime.block_on(async {
            let llm = match store::chat_llm_settings() {
                Ok(llm) => llm,
                Err(e) => return Err(e),
            };
            check_turn(CheckRequest {
                domain,
                db_path,
                log_path,
                node,
                explanation,
                llm,
            })
            .await
        });
        tx.send(CheckEvent::Done(result)).ok();
    });
}
