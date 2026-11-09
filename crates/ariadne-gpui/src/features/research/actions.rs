//! 线① 动作执行：与桌面端同一编排（专用线程 + current-thread tokio + 墙钟兜底），
//! 事件经全局 `subscribe` 订阅转 mpsc——订阅活在线程里，线程结束自动注销。
//! 一次只许一个 run：互斥与取消由视图层的标志位持有。

use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use ariadne_pipeline::research::{self, Budget, Params};
use ariadne_pipeline::run::{subscribe, LlmArgs, PipelineEvent};

use crate::store;

/// 上屏事件（按到达顺序消费）。
pub(crate) enum ResearchEvent {
    /// 阶段开始（阶段标识）。
    StageStart(String),
    /// 阶段结束（阶段标识）。
    StageEnd(String),
    /// 阶段内进展一行。
    Note(String),
    /// 终局；`Err` 为失败文案（含墙钟兜底触发）。
    Done(Result<(), String>),
}

/// 起一次生成（`resume` = 断点续跑；`references` 是用户主动传入的资料；
/// `course_dir` 取缺省布局）。
pub(crate) fn run_generate(
    domain: String,
    resume: bool,
    references: Vec<ariadne_pipeline::research::ReferenceInput>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    tx: Sender<ResearchEvent>,
) {
    std::thread::spawn(move || {
        let event_tx = tx.clone();
        let _subscription = subscribe(Arc::new(move |event: &PipelineEvent| {
            let e = match event {
                PipelineEvent::StageStart { stage } => ResearchEvent::StageStart(stage.to_string()),
                PipelineEvent::StageEnd { stage } => ResearchEvent::StageEnd(stage.to_string()),
                PipelineEvent::Note { message, .. } => ResearchEvent::Note(message.clone()),
            };
            event_tx.send(e).ok();
        }));

        let work_dir = store::app_data_dir();
        std::fs::create_dir_all(&work_dir).ok();
        let config = store::config_candidates().into_iter().find(|p| p.exists());

        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("启动运行时失败: {e}"))
            .and_then(|runtime| {
                // 墙钟兜底：预算只在阶段之间检查，卡在一次 await 里到不了检查点。
                let budget = Budget::default();
                let hard_cap = Duration::from_secs(budget.max_wall_secs.saturating_add(300));
                runtime.block_on(async move {
                    tokio::time::timeout(
                        hard_cap,
                        research::run(Params {
                            domain,
                            live: true,
                            resume,
                            db: None,
                            budget,
                            work_dir: Some(work_dir.display().to_string()),
                            fanout: true,
                            references,
                            course_dir: None,
                            cancel: Some(cancel),
                            llm: LlmArgs {
                                config: config.map(|p| p.display().to_string()),
                                ..Default::default()
                            },
                        }),
                    )
                    .await
                    .map_err(|e| format!("墙钟兜底触发: {e}"))
                    .and_then(|inner| inner.map_err(|e| e.to_string()))
                })
            });
        tx.send(ResearchEvent::Done(result)).ok();
    });
}
