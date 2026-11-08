//! 取消打断的配对收尾：给「已写 tool/call、还没结果」的调用补合成 `tool/result`。
//!
//! 配对不变量（tool-call-result-pairing）不允许悬空：硬弃时后续调用根本没执行，
//! 也必须留下一条带 `Interrupted` 错误的结果，模型下一轮才看得到发生了什么。

use cos::session::SessionEventData;

use super::core::AgentCore;

impl AgentCore {
    /// 给「已记 tool/call、尚无结果」的调用补合成结果（取消打断路径）。
    pub(super) fn log_interrupted_results(
        &self,
        turn: u32,
        step: u32,
        calls: &[cos::llm::ToolCall],
        detail: &str,
    ) {
        for call in calls {
            let content = format!("工具「{}」被取消打断：{detail}", call.name);
            self.session.append(SessionEventData::ToolResult {
                turn,
                step,
                call_id: call.call_id.clone(),
                message: cos::llm::ToolResultMessage {
                    content: content.clone(),
                    call_id: Some(call.call_id.clone()),
                },
                error: Some(cos::session::ToolError {
                    name: "Interrupted".into(),
                    code: "INTERRUPTED".into(),
                }),
            });
            self.emit(
                "tools/result",
                cos::tools::ToolResultPayload {
                    call_id: call.call_id.clone(),
                    name: call.name.clone(),
                    content,
                    is_error: true,
                },
            );
        }
    }
}
