//! 设置页的长耗时动作：连接测试在独立线程 + current-thread tokio 里跑，
//! 结果经 mpsc 回界面（tokio 不上 gpui 执行器，与三条线同一桥接形态）。

use std::sync::mpsc::Sender;

use ariadne_pipeline::run::LlmSettings;

/// 设置页上屏事件。
pub enum SettingsEvent {
    /// 连接测试结束；`Err` 为网关 / 鉴权 / 端点错误原文。
    TestDone(Result<(), String>),
}

/// 用给定设置发一句最小请求。
pub fn test_connection(settings: LlmSettings, tx: Sender<SettingsEvent>) {
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                tx.send(SettingsEvent::TestDone(Err(format!(
                    "启动运行时失败: {error}"
                ))))
                .ok();
                return;
            }
        };
        let result = runtime.block_on(ariadne_pipeline::run::test_connection(&settings));
        tx.send(SettingsEvent::TestDone(result)).ok();
    });
}
