//! 线② 动作执行：一轮（支线对话 / 主线开讲）在独立线程 + tokio 单线程 runtime 里跑，
//! 事件经 mpsc 通道交给 gpui 侧轮询——tokio 未来不上 gpui 执行器（两套 runtime 不混）。
//! 命令审批经同一通道：先发 Broker（视图存着回决议），危险命令再逐条发 Approval。

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use ariadne_pipeline::chat::reference::ReferenceBlock;
use ariadne_pipeline::chat::section::{section_turn, SectionRequest, SectionTarget, SectionTurn};
use ariadne_pipeline::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use ariadne_pipeline::run::approval::{ApprovalBroker, ApprovalContext, ApprovalSink, ShellPolicy};
use ariadne_pipeline::run::{Activity, SectionPhase};
use tokio::sync::watch;

use crate::store;

/// 一轮的产物：支线对话轮 / 主线开讲轮（两条路径的收尾动作不同）。
pub(crate) enum TurnOutcome {
    /// 支线里的一轮（词条追问也走这条）。
    Chat(Box<ChatTurn>),
    /// 主线开讲（开始第一节课 / 下一节 / 重试本节）。
    // 收束正文与折叠数留给后续展示（web 版右栏「本节收束」）；当前只按「结束」处理。
    Section(#[allow(dead_code)] Box<SectionTurn>),
}

/// 一轮对话期间上屏的事件（按到达顺序消费）。
pub(crate) enum ChatEvent {
    /// 本轮审批表（视图存住，用户决议走 `resolve`）。
    Broker(Arc<ApprovalBroker>),
    /// 停止按钮的通道：视图存住发送端，点停止时置 true。
    CancelReady(watch::Sender<bool>),
    /// 一条待确认命令（一次只有一条展示）。
    Approval(ariadne_pipeline::run::approval::ApprovalPrompt),
    /// 正文增量。
    Delta(String),
    /// 一条过程活动（思考增量 / 工具开始与结束）——结构化给视图归并，不预先拍平成一行。
    Activity(Activity),
    /// 换节阶段（收束到第几层 / 开始生成）——收束不产正文，靠它报进度。
    Phase(SectionPhase),
    /// 整轮结束；`Err` 为失败文案。产物装箱：增量事件占大头，别让小负载背大负载的尺寸。
    Done(Result<TurnOutcome, String>),
}

/// 后台轮挂上的出口：事件通道 + 审批表 + 危险命令推送。
struct Wiring {
    tx: Sender<ChatEvent>,
    broker: Arc<ApprovalBroker>,
    approval: Option<ApprovalSink>,
}

/// 起一条后台轮：独立线程 + tokio 单线程 runtime；审批表先发 Broker，危险命令逐条发 Approval。
fn spawn_turn<F, Fut>(tx: Sender<ChatEvent>, work: F)
where
    F: FnOnce(Wiring) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<TurnOutcome, String>> + 'static,
{
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                tx.send(ChatEvent::Done(Err(format!("起运行时失败: {e}"))))
                    .ok();
                return;
            }
        };
        // 审批表：先给视图发 Broker（决议入口），危险命令经 sink 逐条推送。
        let broker = Arc::new(ApprovalBroker::new());
        tx.send(ChatEvent::Broker(broker.clone())).ok();
        let approval_tx = tx.clone();
        let auto_broker = broker.clone();
        let approval: ApprovalSink = Arc::new(move |prompt| {
            // 全权模式在**这一刻**读标记：轮跑到一半打开也即时生效，
            // 不必等下一轮（否则用户点了开关，后面几条还是会弹）。
            // 提权 / 关机 / 起 shell（`always_ask`）例外：全权模式也得点头。
            if store::read_full_access() && !prompt.always_ask {
                auto_broker.resolve(&prompt.call_id, true);
                return;
            }
            approval_tx.send(ChatEvent::Approval(prompt)).ok();
        });
        let wiring = Wiring {
            tx: tx.clone(),
            broker,
            approval: Some(approval),
        };
        let result = runtime.block_on(work(wiring));
        tx.send(ChatEvent::Done(result)).ok();
    });
}

/// 本轮的 shell 策略：白名单 + 应用里「完全访问」开关的当前状态。
/// 每轮开工读一次；轮中途打开由审批 sink 那边即时接管（见 `spawn_turn`）。
fn shell_policy() -> ShellPolicy {
    ShellPolicy {
        full_access: store::read_full_access(),
        ..ShellPolicy::default()
    }
}

/// 在目标支线（`None` = 主干；主线不开放用户输入，该路径留给内部追问）跑一轮。
/// `ask_term` 给出时为术语追问：可见问题由管线组装，`message` 不用。
/// 立即返回：轮在后台线程里跑，事件走 `tx`。
pub(crate) fn run_turn(
    domain: &str,
    message: &str,
    references: Vec<ReferenceBlock>,
    branch: Option<String>,
    ask_term: Option<String>,
    tx: Sender<ChatEvent>,
) {
    let domain = domain.to_string();
    let message = message.to_string();
    let db_path: PathBuf = store::state_db_path();
    let session_dir = store::chat_session_dir(&db_path, &domain);

    spawn_turn(tx, move |wiring| async move {
        let (cancel_tx, cancel_rx) = watch::channel(false);
        wiring.tx.send(ChatEvent::CancelReady(cancel_tx)).ok();
        // 缺 key：错误文案在 store 里已带查找路径
        let llm = store::chat_llm_settings()?;
        let (delta_tx, activity_tx) = (wiring.tx.clone(), wiring.tx.clone());
        let turn = chat_turn(ChatRequest {
            domain,
            db_path,
            session_dir,
            message,
            references,
            branch,
            ask_term,
            llm,
            on_delta: Some(Arc::new(move |s: &str| {
                delta_tx.send(ChatEvent::Delta(s.to_string())).ok();
            })),
            on_activity: Some(Arc::new(move |a: &Activity| {
                activity_tx.send(ChatEvent::Activity(a.clone())).ok();
            })),
            config_path: None,
            approval: Some(ApprovalContext {
                broker: wiring.broker,
                sink: wiring.approval,
                policy: shell_policy(),
            }),
            resume_turn: None,
            cancel: Some(cancel_rx),
        })
        .await?;
        Ok(TurnOutcome::Chat(Box::new(turn)))
    });
}

/// 主线开讲：开始某节 / 下一节 / 重试本节（收束 → 定位置 → 主线开讲）。
/// 立即返回：轮在后台线程里跑，事件走 `tx`。
pub(crate) fn run_section(domain: String, target: SectionTarget, tx: Sender<ChatEvent>) {
    let db_path: PathBuf = store::state_db_path();
    let session_dir = store::chat_session_dir(&db_path, &domain);

    spawn_turn(tx, move |wiring| async move {
        let (cancel_tx, cancel_rx) = watch::channel(false);
        wiring.tx.send(ChatEvent::CancelReady(cancel_tx)).ok();
        let llm = store::chat_llm_settings()?;
        let (delta_tx, activity_tx, phase_tx) =
            (wiring.tx.clone(), wiring.tx.clone(), wiring.tx.clone());
        let done = section_turn(SectionRequest {
            domain,
            db_path,
            session_dir,
            target,
            llm,
            on_delta: Some(Arc::new(move |s: &str| {
                delta_tx.send(ChatEvent::Delta(s.to_string())).ok();
            })),
            on_activity: Some(Arc::new(move |a: &Activity| {
                activity_tx.send(ChatEvent::Activity(a.clone())).ok();
            })),
            on_phase: Some(Arc::new(move |phase: &SectionPhase| {
                phase_tx.send(ChatEvent::Phase(phase.clone())).ok();
            })),
            config_path: None,
            approval: Some(ApprovalContext {
                broker: wiring.broker,
                sink: wiring.approval,
                policy: shell_policy(),
            }),
            cancel: Some(cancel_rx),
        })
        .await?;
        Ok(TurnOutcome::Section(Box::new(done)))
    });
}
