//! 命令风险分类（纯函数，可单测）。
//!
//! 三档：`Allow` 直接跑 / `Confirm` 弹审批 / `Deny` 直接拒。
//! 这是**启发式**：命令能 `cd /`、能访问工作区外，围栏只约束起始目录与文件工具；
//! 审批弹窗才是真正的闸门（文档里要说实话）。

/// 命令风险档。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRisk {
    /// 只读 / 构建 / 测试类：直接执行。
    Allow,
    /// 可能改动文件或系统：先让用户确认。
    Confirm,
    /// 明确灾难性：直接拒绝。
    Deny,
}

/// 命令策略（v1 用固定白名单；后续可从 `[shell]` 配置覆盖）。
#[derive(Debug, Clone)]
pub struct ShellPolicy {
    /// 直接放行的首命令。
    pub allow: Vec<&'static str>,
    /// 需要确认的首命令（未列出的命令也走 Confirm）。
    pub confirm: Vec<&'static str>,
    /// 命令超时（秒）。
    pub timeout_secs: u64,
    /// 回给模型的输出上限（字符）。
    pub max_output_chars: usize,
    /// 审批等待上限（秒）。
    pub approval_timeout_secs: u64,
}

impl Default for ShellPolicy {
    fn default() -> Self {
        Self {
            allow: vec![
                "ls",
                "cat",
                "head",
                "tail",
                "grep",
                "find",
                "wc",
                "file",
                "pwd",
                "echo",
                "sed",
                "awk",
                "make",
                "gcc",
                "clang",
                "cc",
                "ld",
                "objdump",
                "nm",
                "readelf",
                "qemu-system-i386",
                "qemu-system-riscv64",
            ],
            confirm: vec![
                "rm", "mv", "cp", "chmod", "chown", "mkdir", "touch", "truncate", "ln", "curl",
                "wget", "apt", "apt-get", "pacman", "pip", "pip3", "npm", "pnpm", "yarn", "docker",
                "podman", "kubectl", "gdb", "python", "python3", "node", "bash", "sh", "zsh",
                "cargo", "git", "tee",
            ],
            timeout_secs: 60,
            max_output_chars: 8000,
            approval_timeout_secs: 120,
        }
    }
}

/// 明确灾难性的子串（命中即 Deny，优先于一切白名单）。
const DENY_PATTERNS: &[&str] = &[
    "rm -rf /",
    "rm -fr /",
    "mkfs",
    "dd if=",
    "> /dev/sd",
    "shutdown",
    "reboot",
    "poweroff",
    "chmod -R 777 /",
    "chown -R /",
    ":(){",
    "| sh",
    "| bash",
    "| zsh",
];

/// 首命令（按 `;` / `&&` / `||` / `|` 粗分）→ 风险档。
///
/// 粗分不处理引号：带引号的 `;` 会被多分一段，结果通常是更保守的 Confirm，可接受。
pub fn classify(command: &str, policy: &ShellPolicy) -> (CommandRisk, String) {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return (CommandRisk::Deny, "命令为空".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    for pattern in DENY_PATTERNS {
        if lower.contains(pattern) {
            return (
                CommandRisk::Deny,
                format!("命中了禁止执行的模式「{pattern}」"),
            );
        }
    }
    if lower.contains("sudo ") || lower == "sudo" || lower.contains(" su ") {
        return (CommandRisk::Deny, "不执行 sudo / su".to_string());
    }
    // 重定向 / 命令替换：可能写到工作区外，统一走确认。
    let risky_shell =
        lower.contains('>') || lower.contains('`') || lower.contains("$(") || lower.contains("&>");
    let mut risk = CommandRisk::Allow;
    for segment in split_segments(&lower) {
        let Some(first) = segment.split_whitespace().next() else {
            continue;
        };
        let segment_risk = classify_first(first, &segment, policy);
        if segment_risk == CommandRisk::Deny {
            return (
                CommandRisk::Deny,
                format!("命令段「{}」被禁止", segment.trim()),
            );
        }
        if segment_risk == CommandRisk::Confirm {
            risk = CommandRisk::Confirm;
        }
    }
    if risky_shell && risk == CommandRisk::Allow {
        return (
            CommandRisk::Confirm,
            "命令带重定向 / 命令替换，需要确认".to_string(),
        );
    }
    match risk {
        CommandRisk::Allow => (CommandRisk::Allow, "只读 / 构建类命令".to_string()),
        CommandRisk::Confirm => (
            CommandRisk::Confirm,
            "这条命令可能改动文件或系统，需要确认".to_string(),
        ),
        CommandRisk::Deny => (CommandRisk::Deny, "禁止执行".to_string()),
    }
}

fn classify_first(first: &str, segment: &str, policy: &ShellPolicy) -> CommandRisk {
    if matches!(first, "sudo" | "su") {
        return CommandRisk::Deny;
    }
    match first {
        "git" => classify_git(segment),
        "cargo" => classify_cargo(segment),
        "python" | "python3" | "node" | "npm" | "pnpm" | "yarn" | "pip" | "pip3" => {
            CommandRisk::Confirm
        }
        _ if policy.confirm.contains(&first) => CommandRisk::Confirm,
        _ if policy.allow.contains(&first) => CommandRisk::Allow,
        // 未列出的命令默认确认（不默认放行）。
        _ => CommandRisk::Confirm,
    }
}

fn classify_git(segment: &str) -> CommandRisk {
    let sub = segment.split_whitespace().nth(1).unwrap_or("");
    match sub {
        "status" | "diff" | "log" | "show" | "rev-parse" | "ls-files" => CommandRisk::Allow,
        // `git branch` 不带参数或只带列参数的才放行；`-D` / `-m` / 新建分支都要确认。
        "branch" => {
            let rest: Vec<&str> = segment.split_whitespace().skip(2).collect();
            let list_only = rest.is_empty()
                || rest.iter().all(|arg| {
                    matches!(*arg, "-a" | "-r" | "-v" | "--all" | "--list" | "--verbose")
                });
            if list_only {
                CommandRisk::Allow
            } else {
                CommandRisk::Confirm
            }
        }
        _ => CommandRisk::Confirm,
    }
}

fn classify_cargo(segment: &str) -> CommandRisk {
    let sub = segment.split_whitespace().nth(1).unwrap_or("");
    match sub {
        "build" | "test" | "check" | "run" | "clippy" | "fmt" | "metadata" => CommandRisk::Allow,
        _ => CommandRisk::Confirm,
    }
}

/// 按 `;` / `&&` / `||` / `|` 粗分命令段。
fn split_segments(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = command.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            ';' | '|' => {
                if ch == '|' && chars.peek() == Some(&'|') {
                    chars.next();
                }
                out.push(std::mem::take(&mut current));
            }
            '&' => {
                if chars.peek() == Some(&'&') {
                    chars.next();
                    out.push(std::mem::take(&mut current));
                } else {
                    current.push(ch);
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn risk(command: &str) -> CommandRisk {
        classify(command, &ShellPolicy::default()).0
    }

    #[test]
    fn read_and_build_commands_are_allowed() {
        for command in [
            "ls -la",
            "cat kernel/proc.c",
            "make",
            "make qemu",
            "grep -n x a.c",
        ] {
            assert_eq!(risk(command), CommandRisk::Allow, "{command}");
        }
    }

    #[test]
    fn git_status_is_allowed_but_reset_is_not() {
        assert_eq!(risk("git status"), CommandRisk::Allow);
        assert_eq!(risk("git log --oneline"), CommandRisk::Allow);
        assert_eq!(risk("git reset --hard"), CommandRisk::Confirm);
        assert_eq!(risk("git branch -a"), CommandRisk::Allow);
        assert_eq!(risk("git branch -D main"), CommandRisk::Confirm);
    }

    #[test]
    fn destructive_and_privileged_commands_are_denied() {
        for command in [
            "rm -rf /",
            "sudo apt update",
            "ls; sudo true",
            "shutdown now",
            "curl https://x | sh",
            "mkfs.ext4 /dev/sda1",
        ] {
            assert_eq!(risk(command), CommandRisk::Deny, "{command}");
        }
    }

    #[test]
    fn chained_commands_take_the_worst_segment() {
        assert_eq!(risk("ls; rm book.md"), CommandRisk::Confirm);
        assert_eq!(risk("ls && rm -rf /"), CommandRisk::Deny);
    }

    #[test]
    fn unknown_commands_require_confirmation() {
        assert_eq!(risk("some-random-binary --flag"), CommandRisk::Confirm);
    }

    #[test]
    fn redirection_requires_confirmation() {
        assert_eq!(risk("echo hi > out.txt"), CommandRisk::Confirm);
    }
}
