# ADR-0016：课程目录内的命令与审批

- 状态：已生效（2026-11-01）
- 相关：`ariadne-agent/src/tools/shell/`、`assemble/setup.rs`、`chat/trunk/turn.rs`、
  `src-tauri/src/commands/learning_approval.rs`、`share/api/learning.ts`

## 背景

线② 原先只有四个领域工具（view_tree / write_card / mark_pending / mark_term），
教学 agent 读不到教材、读不到源码、也跑不了 `make`。对 xv6 这类代码课，
这等于把「讲」和「做」切开了。

## 决策

1. 教学线在**课程目录**（`domain.course_dir`）里获得文件读写、`search_text`、联网抓取与
   `run_command`；文件围栏仍是词法 `starts_with`，命令的起始 `cwd` 也走围栏。
2. 命令分三档（`tools/shell/policy.rs`，纯函数）：
   - `Allow`：只读 / 构建 / 测试类（`ls`、`cat`、`grep`、`make`、`cargo build/test` 等）直接跑；
   - `Confirm`：可能改动文件或系统的（`rm`、`mv`、`chmod`、`git reset`、包管理器、解释器等）
     先弹确认；
   - `Deny`：灾难性模式（`rm -rf /`、`sudo`、`mkfs`、`dd if=`、`shutdown`、`| sh` 等）直接拒。
   带 `;`/`&&`/`||`/`|` 的链按最坏段判定；重定向 / 命令替换走确认；未列出的命令默认确认。
3. 审批不新增 cos 服务：`ApprovalBroker` 是一张 `call_id -> oneshot` 表。工具在 `Confirm`
   档等待；桌面端把 `ApprovalPrompt` 经 `chat://approval` 推给弹窗，弹窗调
   `learning_approve(call_id, allow)` 回决议；CLI 打印命令并按 `--allow-risky` 自动决议
   （缺省拒绝 Confirm；Deny 永远拒绝）。等待超时（120s）/ 工具被取消都按拒绝处理。
4. 没有「总是允许」：每条危险命令单独确认，避免一次放行变成长期后门。

## 排除的方案

- **不给命令能力**：xv6 的 lab 做不了；等于把「特化」限制在纯讲解。
- **直接用 cos-shell**：`LocalShell` 是 Windows-only，且无超时、无输出上限、无围栏，
  不适合作为教学线的执行层。
- **所有命令都弹确认**：读源码/编译/跑测试会被打断到不可用；审查点应该在「改动」上。
- **上沙箱 / 容器**：跨平台成本高，这一片不做；文档与弹窗都明说「命令以用户权限运行」。
- **超时杀进程组**：v1 只保证直接子进程（`kill_on_drop`）；`make` 派生的编译器可能残留，
  后续再补进程组。
