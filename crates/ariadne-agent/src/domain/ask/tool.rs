//! `ask_user`：把必须由用户拍板的几件事发成一张表单，等一次提交。
//!
//! 交互不改变驱动：工具本身 await 用户的 oneshot；超时/跳过时返回「按最合理假设继续」，
//! 不让整轮无限挂住。宿主（gpui）负责把表单画成卡并把整张答案回填。

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

use super::contract::MAX_ASK_QUESTIONS;
use super::parse::parse_form;
use super::render::render_answer;
use super::sink::AskSink;

/// 默认等待时长：用户离开一会儿也能答；超时后模型自己继续。
pub const DEFAULT_ASK_TIMEOUT: Duration = Duration::from_secs(900);

fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "ask_user".into(),
            code: code.into(),
        },
    )
}

/// `ask_user` 工具。
pub struct AskUserTool {
    sink: Arc<dyn AskSink>,
    timeout: Duration,
}

impl AskUserTool {
    /// 以宿主的提问通道建工具。
    pub fn new(sink: Arc<dyn AskSink>) -> Self {
        Self {
            sink,
            timeout: DEFAULT_ASK_TIMEOUT,
        }
    }

    /// 测试/短等待用。
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

impl Tool for AskUserTool {
    fn name(&self) -> &'static str {
        "ask_user"
    }

    fn description(&self) -> &'static str {
        "向用户发一张提问表单并等待回答。只在「必须由用户拍板、且无法从资料/上下文推断」时用：\
         一次可问多题（最多 6 题），每题 single（单选）/ multiple（多选）/ text（填空）；\
         单选/多选给 2–4 个短选项，填空不要给选项。不要问资料里已有的答案，不要问自己能查的事实。\
         用户跳过或超时后，按最合理假设继续，并在结果里标明这个假设。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "表单标题（可选，一句给人看的话）" },
                "questions": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_ASK_QUESTIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string", "description": "题号（可选；不写自动补 q1、q2…）" },
                            "type": {
                                "type": "string",
                                "enum": ["single", "multiple", "text"],
                                "description": "single 单选 / multiple 多选 / text 填空"
                            },
                            "prompt": { "type": "string", "description": "题干（短、可回答）" },
                            "options": {
                                "type": "array",
                                "items": { "type": "string" },
                                "maxItems": 8,
                                "description": "单选/多选的短选项（2–4 个最合适；填空题不要给）"
                            },
                            "required": {
                                "type": "boolean",
                                "description": "是否必答（默认 true；整张表单仍可跳过）"
                            }
                        },
                        "required": ["type", "prompt"]
                    }
                }
            },
            "required": ["questions"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let sink = self.sink.clone();
        let timeout = self.timeout;
        let call_id = run.call_id.clone();
        let arguments = run.arguments.clone();
        Box::pin(async move {
            let form = match parse_form(&call_id, &arguments) {
                Ok(form) => form,
                Err(message) => return Ok(tool_error("BAD_ASK", message)),
            };
            let receiver = sink.ask(form.clone());
            match tokio::time::timeout(timeout, receiver).await {
                Ok(Ok(answer)) => Ok(ToolOutcome::ok(render_answer(&form, &answer))),
                Ok(Err(_)) => Ok(ToolOutcome::ok(
                    "用户没有回答（提问通道已关闭）。按最合理假设继续，并在结果里标明这个假设。",
                )),
                Err(_) => Ok(ToolOutcome::ok(
                    "用户没有在等待时间内回答。按最合理假设继续，并在结果里标明这个假设。",
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use cos::tools::{ToolCaller, ToolRun};
    use tokio::sync::oneshot;

    use super::*;
    use crate::domain::ask::contract::{
        AskAnswer, AskForm, AskItemAnswer, AskQuestion, AskQuestionKind,
    };

    struct Prefilled {
        answer: AskAnswer,
    }

    impl AskSink for Prefilled {
        fn ask(&self, _form: AskForm) -> oneshot::Receiver<AskAnswer> {
            let (sender, receiver) = oneshot::channel();
            let _ = sender.send(self.answer.clone());
            receiver
        }
    }

    struct Holding {
        sender: Mutex<Option<oneshot::Sender<AskAnswer>>>,
    }

    impl AskSink for Holding {
        fn ask(&self, _form: AskForm) -> oneshot::Receiver<AskAnswer> {
            let (sender, receiver) = oneshot::channel();
            *self.sender.lock().unwrap() = Some(sender);
            receiver
        }
    }

    fn run(arguments: serde_json::Value) -> ToolRun {
        ToolRun {
            call_id: "c1".into(),
            name: "ask_user".into(),
            arguments,
            turn: 1,
            step: 1,
            caller: ToolCaller::default(),
        }
    }

    fn form_arguments() -> serde_json::Value {
        serde_json::json!({
            "title": "开讲前",
            "questions": [
                {"type": "single", "prompt": "起点？", "options": ["零基础", "会别的语言"]},
                {"type": "text", "prompt": "想先弄清什么？", "required": false}
            ]
        })
    }

    fn answer() -> AskAnswer {
        AskAnswer {
            answers: vec![
                AskItemAnswer {
                    id: "q1".into(),
                    values: vec!["零基础".into()],
                    text: None,
                    skipped: false,
                },
                AskItemAnswer {
                    id: "q2".into(),
                    values: Vec::new(),
                    text: Some("先讲环境".into()),
                    skipped: false,
                },
            ],
        }
    }

    #[tokio::test]
    async fn returns_the_whole_form_answer() {
        let sink = Arc::new(Prefilled { answer: answer() });
        let tool = AskUserTool::new(sink).with_timeout(Duration::from_millis(200));
        let outcome = tool
            .execute(&Context::root(), &run(form_arguments()))
            .await
            .unwrap();
        assert!(!outcome.is_error);
        assert!(outcome.content.contains("起点？：零基础"));
        assert!(outcome.content.contains("想先弄清什么？：先讲环境"));
    }

    #[tokio::test]
    async fn skip_is_reported_as_an_assumption() {
        let form = AskForm {
            id: "c1".into(),
            title: None,
            questions: vec![AskQuestion {
                id: "q1".into(),
                kind: AskQuestionKind::Text,
                prompt: "起点？".into(),
                options: Vec::new(),
                required: false,
            }],
        };
        let sink = Arc::new(Prefilled {
            answer: AskAnswer::skipped(&form),
        });
        let tool = AskUserTool::new(sink).with_timeout(Duration::from_millis(200));
        let outcome = tool
            .execute(
                &Context::root(),
                &run(serde_json::json!({
                    "questions": [{"type": "text", "prompt": "起点？", "required": false}]
                })),
            )
            .await
            .unwrap();
        assert!(outcome.content.contains("跳过"));
        assert!(outcome.content.contains("假设"));
    }

    #[tokio::test]
    async fn timeout_lets_the_model_continue() {
        let sink = Arc::new(Holding {
            sender: Mutex::new(None),
        });
        let tool = AskUserTool::new(sink).with_timeout(Duration::from_millis(10));
        let outcome = tool
            .execute(&Context::root(), &run(form_arguments()))
            .await
            .unwrap();
        assert!(outcome.content.contains("没有在等待时间内回答"));
    }

    #[tokio::test]
    async fn invalid_form_is_rejected() {
        let sink = Arc::new(Prefilled {
            answer: AskAnswer::default(),
        });
        let tool = AskUserTool::new(sink);
        let outcome = tool
            .execute(
                &Context::root(),
                &run(serde_json::json!({
                    "questions": [{"type": "single", "prompt": "起点？", "options": ["只有一个"]}]
                })),
            )
            .await
            .unwrap();
        assert!(outcome.is_error);
        assert_eq!(outcome.error.unwrap().code, "BAD_ASK");
    }
}
