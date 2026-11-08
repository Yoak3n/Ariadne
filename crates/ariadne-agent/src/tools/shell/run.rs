//! 命令执行：起一个子进程，带超时与输出收集。
//!
//! 跨平台：Unix 走 `sh -c`，Windows 走 `cmd /C`。`kill_on_drop(true)` 保证超时后
//! 子进程不会留在后台；v1 只保证直接子进程，`make` 派生的编译器可能残留。
//!
//! v1 用 `wait_with_output` 先收全量、再由工具层截断/落盘：超大输出会占内存。
//! 当前边界靠超时与命令策略兜住；后续应改成流式读、边读边截。

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// 一次命令执行的结果。
#[derive(Debug, Clone)]
pub(super) struct ShellOutput {
    /// 标准输出。
    pub stdout: String,
    /// 标准错误。
    pub stderr: String,
    /// 退出码（被信号杀掉时为 None）。
    pub exit_code: Option<i32>,
    /// 是否超时。
    pub timed_out: bool,
}

/// 在 `cwd` 下执行 `command`（最多等 `timeout`）。
pub(super) async fn execute(
    command: &str,
    cwd: &Path,
    timeout: Duration,
) -> Result<ShellOutput, String> {
    #[cfg(windows)]
    let mut process = {
        let mut process = Command::new("cmd");
        process.args(["/C", command]);
        process
    };
    #[cfg(not(windows))]
    let mut process = {
        let mut process = Command::new("sh");
        process.args(["-c", command]);
        process
    };

    process
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let child = process
        .spawn()
        .map_err(|error| format!("起进程失败：{error}"))?;

    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => Ok(ShellOutput {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            exit_code: output.status.code(),
            timed_out: false,
        }),
        Ok(Err(error)) => Err(format!("等待进程失败：{error}")),
        // 超时：future 被丢掉时 `kill_on_drop` 会杀掉直接子进程。
        Err(_) => Ok(ShellOutput {
            stdout: String::new(),
            stderr: String::new(),
            exit_code: None,
            timed_out: true,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ariadne-shell-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn captures_stdout_and_exit_code() {
        let dir = temp_dir("echo");
        let out = execute("echo hello", &dir, Duration::from_secs(5))
            .await
            .unwrap();
        assert!(out.stdout.contains("hello"));
        assert_eq!(out.exit_code, Some(0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn timeout_is_reported_not_hung() {
        let dir = temp_dir("timeout");
        let out = execute("sleep 5", &dir, Duration::from_millis(100))
            .await
            .unwrap();
        assert!(out.timed_out);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
