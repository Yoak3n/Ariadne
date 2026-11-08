//! turn / step 推进：写日志、跑 LLM、执行工具轮。
//!
//! **在途工具打断**：工具执行与取消通道赛跑——取消先到就给一个宽限窗口
//! （[`INTERRUPT_GRACE`]），让工具自行收束（协作式取消：`spawn_research` 正是
//! 借它把 `AbortCause::Parent` 传给子 agent）；宽限内没回来就**硬弃**
//! （丢弃 future）。两条路都要给「已写 tool/call、还没结果」的调用补合成
//! `tool/result`——配对不变量（tool-call-result-pairing）不允许悬空。

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use cos::agent::{AgentErrorPayload, InboxTarget, PreStepDecision, PreStepPayload};
use cos::llm::{
    AssistantMessage, ChunkDelta, ContentBlock, FinishReason, LlmRequest, ToolCall, UserMessage,
};
use cos::session::{AbortCause, RequestHeader, SessionEventData, TurnEndReason};
use futures::StreamExt;
use tokio::sync::oneshot;

use super::core::{AbortHandle, AgentCore, IdleGate, LoopError, Phase};

/// 在途工具被打断后的宽限窗口：先让工具协作收束（子 agent 要时间用
/// `AbortCause::Parent` 收尾），超时才硬弃。
const INTERRUPT_GRACE: Duration = Duration::from_secs(2);

/// 模型调用的空闲上限：连续这么久没有新分片就判定连接已死。
///
/// cos 的 OpenAI 适配器没有给 reqwest client 配 read timeout，一条静默的 SSE
/// 连接会永远挂着。这里兜住它：turn 能收束、run 能结束、`RUNNING` 锁能释放，
/// 续跑才有机会重新发起。压缩摘要是独立的一次模型请求，用同一个上限兜底。
const MODEL_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

impl AgentCore {
    /// 一个 turn：先写 turn/start，再按 step 推进，最后写 turn/end。
    /// 返回 true = 还有待处理输入、应继续下一 turn。
    ///
    /// **同轮续跑**（[`super::ResumeTurn`]）：失败恢复时装配方已把尾部 `turn/end`
    /// 摘掉，驱动器不再写 `turn/start`、不递增轮号，从该轮最后一个 step 之后继续。
    /// 日志里因此始终只有一对 `turn/start` ↔ `turn/end`。
    pub(super) async fn turn(&self) -> Result<bool, LoopError> {
        let handle = self.current_abort_handle().ok_or(LoopError::NotRunning)?;
        let turn = super::resume::begin(self.resume.take(), &self.session, &self.phase)?;
        // 步预算按轮清零：上一轮的「只调工具」计数不带进这一轮。
        self.tool_only_steps.store(0, Ordering::SeqCst);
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
        // 生成线：视野超阈值就先压一次（只改模型视野；会话日志全量保留）。
        // 摘要是一次独立的模型请求，而且挂在 turn 的最前面；不在这里设上限，
        // 主流的空闲超时根本轮不到。
        match tokio::time::timeout(
            MODEL_IDLE_TIMEOUT,
            super::compact::compact_before_request(self),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => {
                return Err(LoopError::Other(format!(
                    "模型 {} 秒没有返回数据，按超时中断",
                    MODEL_IDLE_TIMEOUT.as_secs()
                )));
            }
        }
        // 工具 schema 与 system prompt 来自接缝服务（缺省 = 无工具/无 system）
        let tool_registry = self.agent_ctx.get::<cos::tools::ToolRegistry>().ok();
        let tools: Vec<serde_json::Value> = tool_registry
            .as_ref()
            .map(|registry| registry.schemas())
            .unwrap_or_default();
        // 段快照：渲染 system 的同时记下「这次 system 由哪些段按什么序拼成」，
        // 进 request/header 供事后追溯（只记段名 + 段序，正文不重复记——header 里
        // 已有渲染后的 system）。
        let sections = self
            .agent_ctx
            .get::<cos::system_prompt::PromptSections>()
            .ok();
        let section_trace: Vec<serde_json::Value> = sections
            .as_ref()
            .map(|sections| {
                sections
                    .sections()
                    .iter()
                    .map(|section| {
                        serde_json::json!({ "name": section.name, "order": section.order })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let system = sections.map(|sections| sections.render());
        // 视野按收束地板裁剪（见 [`super::context`]）：无收束记录时等同普通派生
        let messages = super::context::derive_messages_with_floor(&self.session);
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
                    "sections": section_trace,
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
        // 流式期间也能被打断：LLM 往返是整条链路里最长的在途操作（可能几分钟）。
        // 已收的 chunk 都逐条入过账，中断时直接收束——turn() 的 Aborted 路径补 StepEnd。
        let mut cancelled = Box::pin(self.wait_cancelled());
        loop {
            let item = tokio::select! {
                item = stream.next() => item,
                _ = &mut cancelled => return Err(LoopError::Aborted),
                // 每收一个分片就重新计时：这是空闲上限，不是总时长上限。
                _ = tokio::time::sleep(MODEL_IDLE_TIMEOUT) => {
                    return Err(LoopError::Other(format!(
                        "模型 {} 秒没有返回数据，按超时中断",
                        MODEL_IDLE_TIMEOUT.as_secs()
                    )));
                }
            };
            let Some(item) = item else { break };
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
        let has_text = blocks
            .iter()
            .any(|block| matches!(block, ContentBlock::Text { text } if !text.trim().is_empty()));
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

        // 截断必须让调用方看见：正文可能不完整（推理 token 也算预算）。
        // 不能当正常完成——否则空正文/半截 JSON 会被下游误判成「模型没好好写」。
        if finish_reason == Some(FinishReason::Length) {
            return Err(LoopError::Other(
                "llm: 输出被 max_tokens 截断（finish_reason=length）".to_string(),
            ));
        }

        // 空响应不能伪装成完成：网关只回 usage（分片全被丢）时 blocks 为空，
        // 旧逻辑按「无工具调用」判 Completed，下游只能显示「模型没有产出正文」。
        // 这里直接报错，让失败在轮末可见，而不是变成一个空白的成功。
        if !has_text && tool_calls.is_empty() {
            return Err(LoopError::Other(
                "llm: 空响应（没有正文也没有工具调用；网关可能只回 usage）".to_string(),
            ));
        }

        // 落笔提醒：只统计「连续只调工具、没写正文」的步；写正文就清零。
        let nudge = self.note_text_step(has_text);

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
        for (index, call) in tool_calls.iter().enumerate() {
            if handle.is_aborted() {
                // 取消先到：本调用与后续都没执行过——补齐合成结果再收束（配对不变量）。
                self.log_interrupted_results(turn, step, &tool_calls[index..], "取消发生在执行前");
                return Err(LoopError::Aborted);
            }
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
                Some(registry) => {
                    // 在途工具打断：工具执行 vs 取消通道赛跑。
                    let mut executing = Box::pin(registry.execute(&self.agent_ctx, &run));
                    tokio::select! {
                        outcome = &mut executing => outcome,
                        _ = self.wait_cancelled() => {
                            // 协作宽限：工具能自己收束（已经取消子 agent / 停掉抓取）
                            // 就等它——它的真实结果照常入账，模型可见「被中断」。
                            match tokio::time::timeout(INTERRUPT_GRACE, &mut executing).await {
                                Ok(outcome) => outcome,
                                Err(_) => {
                                    // 硬弃：丢弃 future（在途 IO 一并取消），
                                    // 本调用与后续补合成结果。
                                    self.log_interrupted_results(
                                        turn,
                                        step,
                                        &tool_calls[index..],
                                        "宽限内未收束，已硬弃（在途工作随 future 一并取消）",
                                    );
                                    return Err(LoopError::Aborted);
                                }
                            }
                        }
                    }
                }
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
        // 工具都执行完了才投递提醒：取消/中断路径不会把它漏进下一轮。
        if let Some(message) = nudge {
            self.inbox
                .push(InboxTarget::NextStep, UserMessage::new(message));
        }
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
