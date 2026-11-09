//! 线② 动作执行：一轮支线对话在独立线程 + tokio 单线程 runtime 里跑，
//! 事件经 mpsc 通道交给 gpui 侧轮询——tokio 未来不上 gpui 执行器（两套 runtime 不混）。
//! 命令审批经同一通道：先发 Broker（视图存着回决议），危险命令再逐条发 Approval。

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use ariadne_pipeline::chat::trunk::{chat_turn, ChatRequest, ChatTurn};
use ariadne_pipeline::run::approval::{ApprovalBroker, ApprovalContext, ApprovalSink, ShellPolicy};
use ariadne_pipeline::run::Activity;

use crate::store;

/// 一轮对话期间上屏的事件（按到达顺序消费）。
pub(crate) enum ChatEvent {
    /// 本轮的审批表（视图存住，用户决议走 `resolve`）。
    Broker(Arc<ApprovalBroker>),
    /// 一条待确认命令（一次只有一条展示）。
    Approval(ariadne_pipeline::run::approval::ApprovalPrompt),
    /// 正文增量。
    Delta(String),
    /// 过程一行（思考增量 / 工具开始与结束）。
    Activity(String),
    /// 整轮结束（含沉淀计数）；`Err` 为失败文案。Turn 装箱：增量事件占大头，别让小负载背大负载的尺寸。
    Done(Result<Box<ChatTurn>, String>),
}

/// 在目标支线（`None` = 主干；主线不开放用户输入，该路径留给内部追问）跑一轮。
/// `ask_term` 给出时为术语追问：可见问题由管线组装，`message` 不用。
/// 立即返回：轮在后台线程里跑，事件走 `tx`。
pub(crate) fn run_turn(
    domain: &str,
    message: &str,
    branch: Option<String>,
    ask_term: Option<String>,
    tx: Sender<ChatEvent>,
) {
    let domain = domain.to_string();
    let message = message.to_string();
    let db_path: PathBuf = store::state_db_path();
    let session_dir = store::chat_session_dir(&db_path, &domain);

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
        let sink: ApprovalSink = Arc::new(move |prompt| {
            approval_tx.send(ChatEvent::Approval(prompt)).ok();
        });
        let result = runtime.block_on(async {
            let llm = match store::chat_llm_settings() {
                Ok(llm) => llm,
                // 缺 key：错误文案在 store 里已带查找路径
                Err(e) => return Err(e),
            };
            let (delta_tx, activity_tx) = (tx.clone(), tx.clone());
            chat_turn(ChatRequest {
                domain,
                db_path,
                session_dir,
                message,
                branch,
                ask_term,
                llm,
                on_delta: Some(Arc::new(move |s: &str| {
                    delta_tx.send(ChatEvent::Delta(s.to_string())).ok();
                })),
                on_activity: Some(Arc::new(move |a: &Activity| {
                    activity_tx.send(ChatEvent::Activity(activity_line(a))).ok();
                })),
                config_path: None,
                approval: Some(ApprovalContext {
                    broker,
                    sink: Some(sink),
                    policy: ShellPolicy::default(),
                }),
                resume_turn: None,
            })
            .await
        });
        tx.send(ChatEvent::Done(result.map(Box::new))).ok();
    });
}

/// 过程活动转人读一行（与 web 版「过程」折叠行同语义）。
fn activity_line(a: &Activity) -> String {
    match a {
        Activity::Thinking { text } => format!("思考 {text}"),
        Activity::ToolStart {
            name, arguments, ..
        } => format!("工具 {name} {arguments}"),
        Activity::ToolDone { ok: true, .. } => "工具完成".into(),
        Activity::ToolDone { ok: false, .. } => "工具失败/被拒".into(),
    }
}
