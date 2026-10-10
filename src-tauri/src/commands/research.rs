//! 线① 研究管线 IPC：起一次 generate（**长耗时**），把管线事件投影到前端。
//!
//! 桌面端与 CLI 共用同一条编排：这里只做参数适配——产物落应用数据目录、
//! LLM 配置走本地配置文件；管线事件经 [`subscribe`] 逐行转成 `research://event`，
//! 跑完再补一条 `research://finished`（含错误回显）。
//!
//! **为什么是「同步命令 + 专用线程」而不是 async 命令**：管线从头到尾持有 SQLite
//! 连接（`StateDb` 非 `Sync`），它的 future 不是 `Send`，不能交给 Tauri 的异步运行时。
//! 单线程正是这条管线的设计形态（一次一个 run），所以在专用线程里自建
//! current-thread 运行时跑它；命令本身立即返回，进度全靠事件流。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ariadne_pipeline::calibration::Calibration;
use ariadne_pipeline::llm::LlmArgs;
use ariadne_pipeline::output::subscribe;
use ariadne_pipeline::research::{Budget, Params};
use tauri::{AppHandle, Emitter};

use crate::config::{llm, paths};

/// 生成任务的互斥闩（进程级；两次写同一个库会互相打架）。
static RUNNING: AtomicBool = AtomicBool::new(false);

/// 当前运行轮的取消标志（「停止」置位；在途工具经 RunSignal 被协作打断）。
static CANCEL: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

/// 互斥闩的释放守卫：线程无论正常结束还是 panic 都能复位。
struct RunGuard;

impl Drop for RunGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
        if let Ok(mut cancel) = CANCEL.lock() {
            *cancel = None;
        }
    }
}

/// 起一次研究线生成（`resume` = 断点续跑，不重做已完成步）。
///
/// 立即返回；随后从 `research://event` 收阶段进展、从 `research://finished` 收终局。
#[tauri::command]
pub fn research_generate(app: AppHandle, domain: String, resume: bool) -> Result<(), String> {
    let domain = domain.trim().to_string();
    if domain.is_empty() {
        return Err("先给一个领域名（如 Python）".to_string());
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("已有一个生成任务在跑，等它结束再发起".to_string());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut slot) = CANCEL.lock() {
        *slot = Some(cancel.clone());
    }
    let emitter = app.clone();
    std::thread::spawn(move || {
        let _guard = RunGuard;
        let projected = emitter.clone();
        let subscription = subscribe(Arc::new(move |event| {
            let _ = projected.emit("research://event", event.to_line());
        }));
        let result = run_pipeline(&domain, resume, cancel);
        drop(subscription);
        let payload = match &result {
            Ok(()) => serde_json::json!({ "ok": true }),
            Err(error) => serde_json::json!({ "ok": false, "error": error }),
        };
        let _ = emitter.emit("research://finished", payload);
        log::info!("[research] 生成结束：{result:?}");
    });
    Ok(())
}

/// 停止正在跑的生成：置位取消标志——当前轮与在途工具会被协作打断，
/// 子探测以 `AbortCause::Parent` 收尾（见 ADR-0010）。
#[tauri::command]
pub fn research_cancel() -> Result<(), String> {
    match CANCEL.lock() {
        Ok(slot) => match slot.as_ref() {
            Some(flag) => {
                flag.store(true, Ordering::SeqCst);
                Ok(())
            }
            None => Err("当前没有正在跑的生成任务".to_string()),
        },
        Err(_) => Err("取消状态锁不可用".to_string()),
    }
}

/// 在专用线程里跑一次管线（自建 current-thread 运行时；见模块头注释）。
fn run_pipeline(domain: &str, resume: bool, cancel: Arc<AtomicBool>) -> Result<(), String> {
    let work_dir = paths::app_data_dir();
    std::fs::create_dir_all(&work_dir).map_err(|e| format!("创建应用数据目录失败: {e}"))?;
    // LLM 配置：与对话线同一套候选顺序（仓库根 → src-tauri 上级 → 应用数据目录）。
    let config = llm::config_candidates().into_iter().find(|p| p.exists());

    log::info!("[research] 生成启动：领域={domain} resume={resume}");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("启动运行时失败: {e}"))?;
    runtime
        .block_on(ariadne_pipeline::research::run(Params {
            domain: domain.to_string(),
            live: true,
            resume,
            db: None,
            budget: Budget::default(),
            work_dir: Some(work_dir.display().to_string()),
            fanout: true,
            cancel: Some(cancel),
            calibration: Calibration::placeholder(),
            llm: LlmArgs {
                config: config.map(|p| p.display().to_string()),
                api_key: None,
                base_url: None,
                model: None,
            },
        }))
        .map_err(|e| e.to_string())
}
