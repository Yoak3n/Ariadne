//! turn / step 推进：写日志、跑 LLM、执行工具轮。

use std::sync::atomic::Ordering;
use std::sync::Arc;

use cos::agent::{AgentErrorPayload, InboxTarget, PreStepDecision, PreStepPayload};
use cos::llm::{
    AssistantMessage, ChunkDelta, ContentBlock, FinishReason, LlmRequest, ToolCall,
};
use cos::session::{AbortCause, RequestHeader, SessionEventData, TurnEndReason};
use futures::StreamExt;
use tokio::sync::oneshot;

use super::core::{AbortHandle, AgentCore, IdleGate, LoopError, Phase};

impl AgentCore {
    /// 一个 turn：先写 turn/start，再按 step 推进，最后写 turn/end。
    /// 返回 true = 还有待处理输入、应继续下一 turn。
    pub(super) async fn turn(&self) -> Result<bool, LoopError> {
        let handle = self.current_abort_handle().ok_or(LoopError::NotRunning)?;
        let turn = {
            let mut phase = self.phase.lock().unwrap();
            match &mut *phase {
                Phase::Running { turn, .. } => {
                    *turn += 1;
                    *turn
                }
                _ => return Err(LoopError::NotRunning),
            }
        };
        // 先写日志再行动
        self.session.append(SessionEventData::TurnStart { turn });
        if let Err(error) = Self::check_abort(&handle) {
            // 调度前取消：同样闭合 turn（start↔end 配对不变量，先写日志再返回）
            self.session.append(SessionEventData::TurnEnd {
                turn,
                reason: TurnEndReason::Aborted {
                    cause: handle.cause().unwrap_or(AbortCause::User),
                },
            });
            return Err(error);
        }

        let mut turn_ends: Option<TurnEndReason> = None;
        let mut target = InboxTarget::NextTurn;
        let result: Result<(), LoopError> = async {
            loop {
                Self::check_abort(&handle)?;
                let step = {
                    let mut phase = self.phase.lock().unwrap();
                    match &mut *phase {
                        Phase::Running { step, .. } => {
                            *step += 1;
                            *step
                        }
                        _ => return Err(LoopError::NotRunning),
                    }
                };
                let claimed = self.inbox.claim(target);
                // pre-step waterfall：默认 enter（带原消息）；监听器可 Reject / 替换消息
                let payload = PreStepPayload {
                    agent_id: self.id.clone(),
                    messages: claimed,
                    turn,
                    step,
                };
                let decision = self
                    .root
                    .target(self.scope_target())
                    .waterfall("agent/pre-step", payload.clone(), |d| {
                        Box::pin(async move {
                            PreStepDecision::Enter {
                                messages: d.value().messages.clone(),
                            }
                        })
                    })
                    .await
                    .map_err(|error| LoopError::Other(error.to_string()))?;
                Self::check_abort(&handle)?;

                let messages = match decision {
                    PreStepDecision::Reject => {
                        turn_ends = Some(TurnEndReason::Blocked);
                        return Ok(());
                    }
                    PreStepDecision::Enter { messages } => messages,
                };
                if messages.is_empty() {
                    // 空进入：首 step 无消息 → completed；turn 未结束且无新消息 →
                    // 工具结果回流 step（继续）；否则收敛（不花模型调用）
                    if step == 1 {
                        turn_ends = Some(TurnEndReason::Completed);
                        return Ok(());
                    }
                    if turn_ends.is_some() {
                        break;
                    }
                }

                // 先写日志再行动：step/start + user/message
                self.session
                    .append(SessionEventData::StepStart { turn, step });
                for message in &messages {
                    self.session
                        .append(SessionEventData::UserMessage(message.clone()));
                }
                match self.run_step(turn, step, &handle).await {
                    Ok(Some(reason)) => turn_ends = Some(reason),
                    Ok(None) => { /* 工具已执行，turn 继续（结果回流下一 step） */ }
                    Err(LoopError::Aborted) => {
                        turn_ends = Some(TurnEndReason::Aborted {
                            cause: handle.cause().unwrap_or(AbortCause::User),
                        });
                        // 先写日志：失败路径同样闭合 step（step/start 与 step/end 配对）
                        self.session
                            .append(SessionEventData::StepEnd { turn, step });
                        return Err(LoopError::Aborted);
                    }
                    Err(error) => {
                        turn_ends = Some(TurnEndReason::Error {
                            message: error.to_string(),
                        });
                        self.emit(
                            "agent/error",
                            AgentErrorPayload {
                                agent_id: self.id.clone(),
                                turn,
                                step,
                                message: error.to_string(),
                            },
                        );
                        // 先写日志：失败路径同样闭合 step（step/start 与 step/end 配对）
                        self.session
                            .append(SessionEventData::StepEnd { turn, step });
                        return Err(error);
                    }
                }
                self.session
                    .append(SessionEventData::StepEnd { turn, step });

                if turn_ends.is_some() && self.inbox.next_step_len() == 0 {
                    break;
                }
                target = InboxTarget::NextStep;
            }
            Ok(())
        }
        .await;

        // 无论成败，写 turn/end（先写日志）
        let reason = turn_ends.clone().unwrap_or_else(|| match &result {
            Err(LoopError::Aborted) => TurnEndReason::Aborted {
                cause: handle.cause().unwrap_or(AbortCause::User),
            },
            Err(error) => TurnEndReason::Error {
                message: error.to_string(),
            },
            Ok(()) => TurnEndReason::Completed,
        });
        self.session
            .append(SessionEventData::TurnEnd { turn, reason });
        result?;

        if self.inbox.has_pending() {
            Self::check_abort(&handle)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// 一个 step：build_request（agent/request waterfall）→ request/header 日志 →
    /// stream → assistant/chunk 逐条 → assistant/message 日志 →
    /// 工具执行（tool/call 先写日志 → 管线 → tool/result 日志）。
    ///
    /// 返回 `Some(原因)` = turn 收束；`None` = 已执行工具、turn 继续（结果回流下一 step）。
    pub(super) async fn run_step(
        &self,
        turn: u32,
        step: u32,
        handle: &AbortHandle,
    ) -> Result<Option<TurnEndReason>, LoopError> {
        Self::check_abort(handle)?;
        // 工具 schema 与 system prompt 来自接缝服务（缺省 = 无工具/无 system）
        let tool_registry = self.agent_ctx.get::<cos::tools::ToolRegistry>().ok();
        let tools: Vec<serde_json::Value> = tool_registry
            .as_ref()
            .map(|registry| registry.schemas())
            .unwrap_or_default();
        let system = self
            .agent_ctx
            .get::<cos::system_prompt::PromptSections>()
            .ok()
            .map(|sections| sections.render(&tools));
        let messages = self.session.derive_messages();
        let request = LlmRequest {
            system,
            messages,
            tools: tools.clone(),
        };
        // agent/request waterfall：默认 = 当前请求；监听器可替换
        let request = self
            .root
            .target(self.scope_target())
            .waterfall("agent/request", request.clone(), |d| {
                Box::pin(async move { d.value().clone() })
            })
            .await
            .map_err(|error| LoopError::Other(error.to_string()))?;
        Self::check_abort(handle)?;

        // 先写日志再行动：request/header
        self.session.append(SessionEventData::RequestHeader {
            header: RequestHeader {
                config: serde_json::json!({
                    "provider": self.options.provider,
                    "model": self.options.model,
                    "maxTokens": self.options.max_tokens,
                }),
                system: request.system.clone(),
                tools: if request.tools.is_empty() {
                    None
                } else {
                    Some(serde_json::json!(request.tools))
                },
            },
        });

        let mut blocks: Vec<ContentBlock> = Vec::new();
        let mut usage = None;
        let mut finish_reason: Option<FinishReason> = None;
        let mut stream = self.adapter.stream(&request);
        while let Some(item) = stream.next().await {
            Self::check_abort(handle)?;
            match item {
                Ok(chunk) => {
                    // 终结分片 = 控制信息（非内容）：记录结束原因，不入会话日志
                    if let ChunkDelta::Finish { reason } = chunk.delta {
                        finish_reason = Some(reason);
                        continue;
                    }
                    // 先写日志：chunk 逐条入账
                    self.session.append(SessionEventData::AssistantChunk {
                        turn,
                        step,
                        chunk: chunk.clone(),
                    });
                    if chunk.usage.is_some() {
                        usage = chunk.usage;
                    }
                    match chunk.delta {
                        ChunkDelta::Text { text } => {
                            if text.is_empty() {
                                continue;
                            }
                            // 相邻文本块合并（同 dsh BlockAssembler）
                            match blocks.last_mut() {
                                Some(ContentBlock::Text { text: tail }) => tail.push_str(&text),
                                _ => blocks.push(ContentBlock::Text { text }),
                            }
                        }
                        ChunkDelta::Thinking { text } => {
                            if text.is_empty() {
                                continue;
                            }
                            // 推理与正文分开成块（消费方选择性展示）
                            match blocks.last_mut() {
                                Some(ContentBlock::Thinking { text: tail }) => tail.push_str(&text),
                                _ => blocks.push(ContentBlock::Thinking { text }),
                            }
                        }
                        ChunkDelta::ToolUse { call } => blocks.push(ContentBlock::ToolUse { call }),
                        ChunkDelta::Finish { .. } => unreachable!("已在上方拦截"),
                    }
                }
                Err(error) => return Err(LoopError::Llm(error)),
            }
        }
        Self::check_abort(handle)?;

        // 先写日志：assistant/message（推导历史用这条）
        let tool_calls: Vec<ToolCall> = blocks
            .iter()
            .filter_map(|block| match block {
                ContentBlock::ToolUse { call } => Some(call.clone()),
                ContentBlock::Text { .. } | ContentBlock::Thinking { .. } => None,
            })
            .collect();
        self.session.append(SessionEventData::AssistantMessage {
            turn,
            step,
            message: AssistantMessage::new(blocks),
            usage,
        });

        if tool_calls.is_empty() && finish_reason != Some(FinishReason::ToolCalls) {
            return Ok(Some(TurnEndReason::Completed));
        }
        if tool_calls.is_empty() {
            // 模型显式请求工具（finish: tool-calls）但未产出任何工具块（适配器异常）：
            // 按完成处理，避免死循环（不执行空工具轮）
            return Ok(Some(TurnEndReason::Completed));
        }

        // 先写日志再行动：tool/call ×N（模型序、顺序执行）
        for call in &tool_calls {
            self.session.append(SessionEventData::ToolCall {
                turn,
                step,
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                arguments: call.arguments.clone(),
            });
        }
        // 执行管线（tools 服务缺省 → 错误结果）
        for call in &tool_calls {
            Self::check_abort(handle)?;
            let run = cos::tools::ToolRun {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                arguments: parse_arguments(&call.arguments),
                turn,
                step,
                caller: cos::tools::ToolCaller {
                    role: self
                        .options
                        .role
                        .clone()
                        .unwrap_or_else(|| "agent".to_string()),
                },
            };
            let outcome = match &tool_registry {
                Some(registry) => registry.execute(&self.agent_ctx, &run).await,
                None => cos::tools::ToolOutcome::error(
                    "tools 服务未注册".to_string(),
                    cos::session::ToolError {
                        name: "ToolRegistry".into(),
                        code: "NO_TOOLS".into(),
                    },
                ),
            };
            // 写日志：tool/result（先写日志）
            self.session.append(SessionEventData::ToolResult {
                turn,
                step,
                call_id: call.call_id.clone(),
                message: cos::llm::ToolResultMessage {
                    content: outcome.content.clone(),
                    call_id: Some(call.call_id.clone()),
                },
                error: outcome.error.clone(),
            });
            // 实时通知（冻结结果之后）
            self.emit(
                "tools/result",
                cos::tools::ToolResultPayload {
                    call_id: call.call_id.clone(),
                    name: call.name.clone(),
                    content: outcome.content,
                    is_error: outcome.is_error,
                },
            );
        }
        Self::check_abort(handle)?;
        Ok(None)
    }
}
/// 驱动器任务入口：循环 + 收敛。
pub(super) async fn kick(core: Arc<AgentCore>) {
    core.drive().await;
}

/// 解析模型产出的参数（同 dsh `parseArguments`）：空串 → `{}`，非法 JSON → 原串文本。
pub(super) fn parse_arguments(raw: &str) -> serde_json::Value {
    if raw.trim().is_empty() {
        return serde_json::json!({});
    }
    serde_json::from_str(raw).unwrap_or(serde_json::Value::String(raw.to_string()))
}

/// 等待活跃标志清除（`when_idle` 的实现）。
pub(super) async fn wait_idle(gate: Arc<IdleGate>) {
    loop {
        if !gate.active.load(Ordering::Acquire) {
            return;
        }
        let (sender, receiver) = oneshot::channel();
        {
            let mut waiters = gate.waiters.lock().unwrap();
            if !gate.active.load(Ordering::Acquire) {
                return;
            }
            waiters.push(sender);
        }
        let _ = receiver.await;
    }
}
