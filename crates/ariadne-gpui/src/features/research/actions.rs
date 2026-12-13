//! 线① 动作执行：与桌面端同一编排（专用线程 + current-thread tokio + 墙钟兜底），
//! 事件经全局 `subscribe` 订阅转 mpsc——订阅活在线程里，线程结束自动注销。
//! 一次只许一个 run：互斥与取消由视图层的标志位持有。
//!
//! 澄清（grill）与生成共用同一个事件出口；提问卡走 [`PendingQuestions`]：
//! `ask_user` 工具把问题发进 mpsc，UI 回填 oneshot，工具继续。

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ariadne_pipeline::research::{
    self, Budget, GrillParams, GrillReply, Params, ReviseParams, RevisionPlanResult,
    SpecFillParams, SpecFillReport,
};
use ariadne_pipeline::research::{AskAnswer, AskForm, AskSink};
use ariadne_pipeline::run::{subscribe, LlmArgs, LlmSettings, PipelineEvent};
use tokio::sync::oneshot;

use crate::store;

/// 上屏事件（按到达顺序消费）。
pub enum ResearchEvent {
    /// 阶段开始（阶段标识）。
    StageStart(String),
    /// 阶段结束（阶段标识）。
    StageEnd(String),
    /// 阶段内进展一行。
    Note(String),
    /// 生成中的提问表单。
    Question(AskForm),
    /// 澄清一轮结束。
    GrillDone(Result<Box<GrillReply>, String>),
    /// 补规格结束。
    FillDone(Result<SpecFillReport, String>),
    /// 修改方案（只出方案，未写库）。
    CompletionPlan(Result<Box<RevisionPlanResult>, String>),
    /// 生成终局；`Err` 为失败文案（含墙钟兜底触发）。
    Done(Result<(), String>),
}

/// 待答问题表：`ask_user` 等回答，UI 答完回填。
pub struct PendingQuestions {
    tx: Mutex<Sender<ResearchEvent>>,
    pending: Mutex<HashMap<String, (AskForm, oneshot::Sender<AskAnswer>)>>,
}

impl PendingQuestions {
    /// 以事件出口建表。
    pub fn new(tx: Sender<ResearchEvent>) -> Arc<Self> {
        Arc::new(Self {
            tx: Mutex::new(tx),
            pending: Mutex::new(HashMap::new()),
        })
    }

    /// 用户提交/跳过整张表单。
    pub fn answer(&self, id: &str, answer: AskAnswer) {
        let sender = self.pending.lock().unwrap().remove(id);
        if let Some((_, sender)) = sender {
            let _ = sender.send(answer);
        }
    }

    /// 收尾：把还挂着的表单全部按「跳过」回填，避免工具线程悬着。
    pub fn cancel_all(&self) {
        let mut pending = self.pending.lock().unwrap();
        for (_, (form, sender)) in pending.drain() {
            let _ = sender.send(AskAnswer::skipped(&form));
        }
    }
}

impl AskSink for PendingQuestions {
    fn ask(&self, form: AskForm) -> oneshot::Receiver<AskAnswer> {
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap()
            .insert(form.id.clone(), (form.clone(), tx));
        let _ = self.tx.lock().unwrap().send(ResearchEvent::Question(form));
        rx
    }
}

/// 一次生成的输入（参数打包，避免 8 个位置参数）。
pub struct GenerateRequest {
    pub domain: String,
    pub domain_id: Option<String>,
    pub brief: Option<String>,
    pub resume: bool,
    pub regrow: bool,
    pub references: Vec<ariadne_pipeline::research::ReferenceInput>,
}

/// 起一次生成（`domain_id` = 已种子的领域；`brief` = 澄清结果）。
pub fn run_generate(
    request: GenerateRequest,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    ask: Arc<PendingQuestions>,
    tx: Sender<ResearchEvent>,
) {
    let GenerateRequest {
        domain,
        domain_id,
        brief,
        resume,
        regrow,
        references,
    } = request;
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
        let config = ariadne_pipeline::run::active_config_path()
            .display()
            .to_string();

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
                            domain_id,
                            brief,
                            ask: Some(ask as Arc<dyn AskSink>),
                            live: true,
                            resume,
                            regrow,
                            db: None,
                            budget,
                            work_dir: Some(work_dir.display().to_string()),
                            fanout: true,
                            references,
                            course_dir: None,
                            cancel: Some(cancel),
                            llm: LlmArgs {
                                config: Some(config),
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

/// 让修订 agent 出一份「补齐框架」方案（干跑，不写库）。
pub fn run_completion_plan(
    domain_id: String,
    domain: String,
    requirement: String,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    ask: Arc<PendingQuestions>,
    tx: Sender<ResearchEvent>,
) {
    std::thread::spawn(move || {
        let work_dir = store::app_data_dir();
        std::fs::create_dir_all(&work_dir).ok();
        let backup_dir = work_dir.join("backups");
        let db_path = store::state_db_path();
        // 连续对话与澄清共用一个 transcript：用户要求先落盘，agent 回复由事件侧落盘。
        store::append_grill_answer(&db_path, &domain, &requirement).ok();
        let config = ariadne_pipeline::run::active_config_path()
            .display()
            .to_string();
        let config_path = Some(config.clone());
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("启动运行时失败: {e}"))
            .and_then(|runtime| {
                runtime.block_on(async move {
                    let settings = LlmSettings::resolve(LlmArgs {
                        config: Some(config),
                        ..Default::default()
                    })
                    .map_err(|e| e.to_string())?;
                    research::plan_revision(ReviseParams {
                        domain_id,
                        domain,
                        requirement,
                        db_path,
                        work_dir,
                        backup_dir,
                        llm: settings,
                        cancel: Some(cancel),
                        ask: Some(ask as Arc<dyn AskSink>),
                        research: true,
                        config: config_path,
                    })
                    .await
                })
            });
        tx.send(ResearchEvent::CompletionPlan(result.map(Box::new)))
            .ok();
    });
}

/// 起一轮补规格（只给缺规格的节点）。
pub fn run_fill_specs(
    domain_id: String,
    domain: String,
    brief: Option<String>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    tx: Sender<ResearchEvent>,
) {
    std::thread::spawn(move || {
        let work_dir = store::app_data_dir();
        std::fs::create_dir_all(&work_dir).ok();
        let config = ariadne_pipeline::run::active_config_path()
            .display()
            .to_string();
        let db_path = store::state_db_path();
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("启动运行时失败: {e}"))
            .and_then(|runtime| {
                runtime.block_on(async move {
                    let settings = LlmSettings::resolve(LlmArgs {
                        config: Some(config),
                        ..Default::default()
                    })
                    .map_err(|e| e.to_string())?;
                    research::fill_specs(SpecFillParams {
                        domain_id,
                        domain,
                        db_path,
                        work_dir,
                        node_ids: Vec::new(),
                        brief,
                        llm: settings,
                        cancel: Some(cancel),
                    })
                    .await
                })
            });
        tx.send(ResearchEvent::FillDone(result)).ok();
    });
}

/// 起一轮澄清（多轮由 UI 每轮调用一次）。
pub fn run_grill(
    domain: String,
    message: String,
    brief: Option<String>,
    framework: Option<String>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    ask: Arc<PendingQuestions>,
    tx: Sender<ResearchEvent>,
) {
    std::thread::spawn(move || {
        let work_dir = store::app_data_dir();
        std::fs::create_dir_all(&work_dir).ok();
        let config = ariadne_pipeline::run::active_config_path()
            .display()
            .to_string();

        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("启动运行时失败: {e}"))
            .and_then(|runtime| {
                runtime.block_on(async move {
                    let settings = LlmSettings::resolve(LlmArgs {
                        config: Some(config),
                        ..Default::default()
                    })
                    .map_err(|e| e.to_string())?;
                    research::grill_turn(GrillParams {
                        domain,
                        message,
                        brief,
                        framework,
                        work_dir,
                        llm: settings,
                        cancel: Some(cancel),
                        ask: ask as Arc<dyn AskSink>,
                    })
                    .await
                })
            });
        tx.send(ResearchEvent::GrillDone(result.map(Box::new))).ok();
    });
}
