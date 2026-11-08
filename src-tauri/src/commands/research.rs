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

use ariadne_agent::domain::CourseRevisionSubmission;
use ariadne_pipeline::research::{
    apply_revision, plan_revision, restart_course, RestartReport, ReviseParams, RevisionApplied,
    RevisionPlanResult,
};
use ariadne_pipeline::research::{Budget, Params, ReferenceInput};
use ariadne_pipeline::run::subscribe;
use ariadne_pipeline::run::{LlmArgs, LlmSettings};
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

/// 是否有生成任务在跑（课程级删除等破坏性操作先查它）。
pub(crate) fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// 起一次研究线生成（`resume` = 断点续跑，不重做已完成步）。
///
/// `references` 是用户主动传入的参考资料（本地文件 / URL / 粘贴文本）：
/// 管线先解析它们，再进六阶段生成。
///
/// 立即返回；随后从 `research://event` 收阶段进展、从 `research://finished` 收终局。
#[tauri::command]
pub fn research_generate(
    app: AppHandle,
    domain: String,
    resume: bool,
    references: Option<Vec<ReferenceInput>>,
    course_dir: Option<String>,
) -> Result<(), String> {
    let domain = domain.trim().to_string();
    if domain.is_empty() {
        return Err("先写一句学习需求（如：我想在两周内上手 Python 异步编程）".to_string());
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("已有一个生成任务在跑，等它结束再发起".to_string());
    }
    // 守卫先建、再 move 进线程：spawn 本身 panic 时闭包会被丢弃，
    // Drop 仍能把 RUNNING 复位（建在线程里则漏掉这一种）。
    let guard = RunGuard;
    let references = references.unwrap_or_default();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut slot) = CANCEL.lock() {
        *slot = Some(cancel.clone());
    }
    let emitter = app.clone();
    std::thread::spawn(move || {
        let _guard = guard;
        let projected = emitter.clone();
        let subscription = subscribe(Arc::new(move |event| {
            let _ = projected.emit("research://event", event.to_line());
        }));
        let result = run_pipeline(&domain, resume, references, course_dir, cancel);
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

/// 起一次课程修订规划（长耗时；只出方案，不写库）。
///
/// 与生成共用 `RUNNING` / `CANCEL`：修订读同一张图、同一个库，不能和生成并发。
/// 进度走 `research://event` 的 `revise` note；终局走 `revision://finished`
/// （`{ ok, plan?, error? }`）。
#[tauri::command]
pub fn course_revision_plan(
    app: AppHandle,
    domain_id: String,
    domain: String,
    requirement: String,
) -> Result<(), String> {
    let domain_id = domain_id.trim().to_string();
    let domain = domain.trim().to_string();
    let requirement = requirement.trim().to_string();
    if domain_id.is_empty() || domain.is_empty() {
        return Err("没有选中的课程".to_string());
    }
    if requirement.is_empty() {
        return Err("先写一句修改要求（如：预备太难，先讲发展历史）".to_string());
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("已有一个生成 / 修订任务在跑，等它结束再发起".to_string());
    }
    let guard = RunGuard;
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut slot) = CANCEL.lock() {
        *slot = Some(cancel.clone());
    }
    let emitter = app.clone();
    std::thread::spawn(move || {
        let _guard = guard;
        let projected = emitter.clone();
        let subscription = subscribe(Arc::new(move |event| {
            let _ = projected.emit("research://event", event.to_line());
        }));
        let result = run_revision_plan(&domain_id, &domain, &requirement, cancel);
        drop(subscription);
        let payload = match &result {
            Ok(plan) => serde_json::json!({ "ok": true, "plan": plan }),
            Err(error) => serde_json::json!({ "ok": false, "error": error }),
        };
        let _ = emitter.emit("revision://finished", payload);
        log::info!("[revision] 修订方案结束：{:?}", result.map(|_| ()));
    });
    Ok(())
}

fn run_revision_plan(
    domain_id: &str,
    domain: &str,
    requirement: &str,
    cancel: Arc<AtomicBool>,
) -> Result<RevisionPlanResult, String> {
    let work_dir = paths::app_data_dir();
    std::fs::create_dir_all(&work_dir).map_err(|e| format!("创建应用数据目录失败: {e}"))?;
    let config = llm::config_candidates().into_iter().find(|p| p.exists());
    let settings = LlmSettings::resolve(LlmArgs {
        config: config.map(|p| p.display().to_string()),
        api_key: None,
        base_url: None,
        model: None,
    })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("启动运行时失败: {e}"))?;
    let db_path = paths::state_db_path();
    let backup_dir = work_dir.join("revisions");
    runtime.block_on(async move {
        tokio::time::timeout(
            std::time::Duration::from_secs(600),
            plan_revision(ReviseParams {
                domain_id: domain_id.to_string(),
                domain: domain.to_string(),
                requirement: requirement.to_string(),
                db_path,
                work_dir,
                backup_dir,
                llm: settings,
                cancel: Some(cancel),
            }),
        )
        .await
        .map_err(|_| "修订规划超时（10 分钟）".to_string())?
    })
}

/// 应用一份修订方案（预览确认后调用；事务 + 备份 + 整图校验）。
#[tauri::command]
pub fn course_revision_apply(
    domain_id: String,
    revision: CourseRevisionSubmission,
) -> Result<RevisionApplied, String> {
    if is_running() {
        return Err("生成 / 修订任务正在跑，等它结束再应用".to_string());
    }
    let db = ariadne_pipeline::db::StateDb::open(&paths::state_db_path())?;
    let backup_dir = paths::app_data_dir().join("revisions");
    let (applied, _report) = apply_revision(&db, &domain_id, &revision, &backup_dir, false)?;
    Ok(applied)
}

/// 重开课程：归档旧会话、清当前位置与学习状态；图谱 / 规格 / 卡片都不动。
#[tauri::command]
pub fn course_restart(
    domain_id: String,
    domain: String,
    start_node: Option<String>,
) -> Result<RestartReport, String> {
    if is_running() {
        return Err("生成 / 修订任务正在跑，等它结束再重开".to_string());
    }
    let db_path = paths::state_db_path();
    let db = ariadne_pipeline::db::StateDb::open(&db_path)?;
    let chat_dir = paths::chat_session_dir(&db_path, &domain);
    restart_course(&db, &domain_id, &chat_dir, start_node.as_deref())
}

/// 在专用线程里跑一次管线（自建 current-thread 运行时；见模块头注释）。
fn run_pipeline(
    domain: &str,
    resume: bool,
    references: Vec<ReferenceInput>,
    course_dir: Option<String>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let work_dir = paths::app_data_dir();
    std::fs::create_dir_all(&work_dir).map_err(|e| format!("创建应用数据目录失败: {e}"))?;
    // LLM 配置：与对话线同一套候选顺序（仓库根 → src-tauri 上级 → 应用数据目录）。
    let config = llm::config_candidates().into_iter().find(|p| p.exists());

    log::info!(
        "[research] 生成启动：需求={domain} resume={resume} 参考资料={} 份",
        references.len()
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("启动运行时失败: {e}"))?;
    // 墙钟兜底：预算里的 max_wall_secs 只在阶段之间检查，卡在一次 await 里
    // 永远到不了检查点。这里给它一个真正的 deadline，保证 run 一定会返回、
    // `research://finished` 一定会发出、RunGuard 一定会释放 RUNNING。
    let budget = Budget::default();
    let hard_cap = std::time::Duration::from_secs(budget.max_wall_secs.saturating_add(300));
    runtime.block_on(async move {
        tokio::time::timeout(
            hard_cap,
            ariadne_pipeline::research::run(Params {
                domain: domain.to_string(),
                live: true,
                resume,
                db: None,
                budget,
                work_dir: Some(work_dir.display().to_string()),
                fanout: true,
                references,
                course_dir: course_dir.map(std::path::PathBuf::from),
                cancel: Some(cancel),
                llm: LlmArgs {
                    config: config.map(|p| p.display().to_string()),
                    api_key: None,
                    base_url: None,
                    model: None,
                },
            }),
        )
        .await
        .map_err(|_| "生成超时（墙钟上限），已停止；可断点续跑".to_string())?
        .map_err(|e| e.to_string())
    })
}
