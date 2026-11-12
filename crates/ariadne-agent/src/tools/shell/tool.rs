//! `run_command`：在课程目录里执行一条命令（危险命令先审批）。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};
use futures::future::BoxFuture;

use super::approval::{ApprovalBroker, ApprovalPrompt, ApprovalSink};
use super::policy::{classify, CommandRisk, ShellPolicy};
use super::run::{execute, ShellOutput};
use crate::tools::fs::Workspace;

/// 命令超时上限（模型给更大也截到这里）。
const MAX_TIMEOUT_SECS: u64 = 300;
/// 审批请求里命令的最大展示长度。
const PROMPT_COMMAND_CHARS: usize = 500;

/// `run_command`：在课程目录里执行命令。
pub struct RunCommandTool {
    ws: Workspace,
    policy: ShellPolicy,
    broker: Arc<ApprovalBroker>,
    sink: Option<ApprovalSink>,
}

impl RunCommandTool {
    /// 以工作区 + 策略 + 审批表建工具。
    pub fn new(
        ws: Workspace,
        policy: ShellPolicy,
        broker: Arc<ApprovalBroker>,
        sink: Option<ApprovalSink>,
    ) -> Self {
        Self {
            ws,
            policy,
            broker,
            sink,
        }
    }
}

impl Tool for RunCommandTool {
    fn name(&self) -> &'static str {
        "run_command"
    }

    fn description(&self) -> &'static str {
        "在课程目录里执行一条 shell 命令，返回退出码与输出。只读/构建类命令直接跑；\
         改动文件或系统的命令会先请求用户确认。工作目录默认是课程目录根。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "要执行的 shell 命令" },
                "cwd": { "type": "string", "description": "工作目录（相对课程目录根；缺省 .）" },
                "timeout_secs": { "type": "integer", "description": "超时秒数（缺省 60，上限 300）" }
            },
            "required": ["command"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> BoxFuture<'static, Result<ToolOutcome, ToolError>> {
        let ws = self.ws.clone();
        let policy = self.policy.clone();
        let broker = self.broker.clone();
        let sink = self.sink.clone();
        let call_id = run.call_id.clone();
        let args = run.arguments.clone();
        Box::pin(async move {
            let Some(command) = args.get("command").and_then(|value| value.as_str()) else {
                return Ok(tool_error("BAD_ARGS", "缺少参数 command"));
            };
            let command = command.trim().to_string();
            if command.is_empty() {
                return Ok(tool_error("BAD_ARGS", "command 不能为空"));
            }
            let raw_cwd = args
                .get("cwd")
                .and_then(|value| value.as_str())
                .unwrap_or(".");
            let cwd: PathBuf = match ws.resolve(raw_cwd) {
                Ok(path) => path,
                Err(error) => return Ok(tool_error("OUT_OF_ROOT", &error)),
            };
            match tokio::fs::metadata(&cwd).await {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => {
                    return Ok(tool_error(
                        "NOT_A_DIR",
                        format!("不是目录：{}", cwd.display()),
                    ))
                }
                Err(error) => {
                    return Ok(tool_error(
                        "NOT_FOUND",
                        format!("{}：{error}", cwd.display()),
                    ))
                }
            }

            let (risk, reason) = classify(&command, &policy);
            if risk == CommandRisk::Deny {
                return Ok(tool_error(
                    "DENIED",
                    format!("这条命令被策略禁止：{reason}"),
                ));
            }
            // 全权模式免掉普通 Confirm；ConfirmAlways（提权 / 关机 / 起 shell）仍要人工点头。
            if needs_approval(&policy, risk) {
                let prompt = ApprovalPrompt {
                    call_id: call_id.clone(),
                    command: truncate(&command, PROMPT_COMMAND_CHARS),
                    cwd: cwd.display().to_string(),
                    reason,
                    always_ask: risk == CommandRisk::ConfirmAlways,
                };
                let allowed = broker
                    .ask(
                        prompt,
                        sink.as_ref(),
                        Duration::from_secs(policy.approval_timeout_secs),
                    )
                    .await;
                if !allowed {
                    return Ok(tool_error(
                        "NOT_APPROVED",
                        "用户拒绝或没有确认这条命令；换一条只读/构建类命令，或请用户手动执行。",
                    ));
                }
            }

            let timeout = args
                .get("timeout_secs")
                .and_then(|value| value.as_u64())
                .map(|value| value.clamp(1, MAX_TIMEOUT_SECS))
                .unwrap_or(policy.timeout_secs);
            let output = match execute(&command, &cwd, Duration::from_secs(timeout)).await {
                Ok(output) => output,
                Err(error) => return Ok(tool_error("SPAWN", error)),
            };
            let body = render(&command, &output);
            let spilled = spill_if_long(&ws, &call_id, &body, policy.max_output_chars).await;
            let body = match spilled {
                Some(path) => format!(
                    "{}\n…（输出已截断，完整输出：{path}）",
                    truncate(&body, policy.max_output_chars)
                ),
                None => body,
            };
            Ok(ToolOutcome::ok(body))
        })
    }
}

fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "run_command".into(),
            code: code.into(),
        },
    )
}

fn render(command: &str, output: &ShellOutput) -> String {
    let mut body = format!("$ {command}\n");
    if output.timed_out {
        body.push_str("（超时；已杀掉直接子进程）\n");
    } else {
        body.push_str(&format!(
            "退出码：{}\n",
            output
                .exit_code
                .map(|code| code.to_string())
                .unwrap_or_else(|| "无（被信号终止）".to_string())
        ));
    }
    body.push_str("--- stdout ---\n");
    body.push_str(if output.stdout.trim().is_empty() {
        "(空)"
    } else {
        output.stdout.trim_end()
    });
    body.push_str("\n--- stderr ---\n");
    body.push_str(if output.stderr.trim().is_empty() {
        "(空)"
    } else {
        output.stderr.trim_end()
    });
    body.push('\n');
    body
}

/// 超过上限时把完整输出落盘到 `.ariadne/shell/<call_id>.log`，返回相对路径。
async fn spill_if_long(
    ws: &Workspace,
    call_id: &str,
    body: &str,
    max_chars: usize,
) -> Option<String> {
    if body.chars().count() <= max_chars {
        return None;
    }
    let safe_id: String = call_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    let safe_id = if safe_id.is_empty() {
        "command".to_string()
    } else {
        safe_id
    };
    let relative = format!(".ariadne/shell/{safe_id}.log");
    let path = ws.resolve(&relative).ok()?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.ok()?;
    }
    tokio::fs::write(&path, body.as_bytes()).await.ok()?;
    Some(relative)
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// 这一档风险要不要弹审批。
///
/// - `ConfirmAlways`：总是问（全权模式也不跳过）；
/// - `Confirm`：全权模式直接跑；
/// - `Allow` / `Deny`：不走审批（后者在上面的分支里直接拒绝）。
fn needs_approval(policy: &ShellPolicy, risk: CommandRisk) -> bool {
    match risk {
        CommandRisk::ConfirmAlways => true,
        CommandRisk::Confirm => !policy.full_access,
        CommandRisk::Allow | CommandRisk::Deny => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_access_skips_confirm_but_deny_is_still_rejected() {
        let mut policy = ShellPolicy::default();
        assert!(needs_approval(&policy, CommandRisk::Confirm));
        assert!(needs_approval(&policy, CommandRisk::ConfirmAlways));
        policy.full_access = true;
        assert!(!needs_approval(&policy, CommandRisk::Confirm));
        // 提权 / 关机 / 起 shell：全权模式也仍然要问。
        assert!(needs_approval(&policy, CommandRisk::ConfirmAlways));
        // Deny 不走审批函数：它在上面的分支里被直接拒绝（全权模式也一样）。
        assert!(!needs_approval(&policy, CommandRisk::Deny));
        assert!(!needs_approval(&policy, CommandRisk::Allow));
    }

    #[test]
    fn output_is_rendered_with_both_streams() {
        let body = render(
            "make",
            &ShellOutput {
                stdout: "ok\n".into(),
                stderr: "warn\n".into(),
                exit_code: Some(0),
                timed_out: false,
            },
        );
        assert!(body.contains("$ make"));
        assert!(body.contains("退出码：0"));
        assert!(body.contains("ok"));
        assert!(body.contains("warn"));
    }

    #[test]
    fn long_text_is_truncated_by_chars() {
        let text = "汉".repeat(10);
        assert_eq!(truncate(&text, 5).chars().count(), 6);
    }
}
