//! 研究线的三上限与熔断（P4）：到顶不再叫新模型轮，交付「部分框架 + 未覆盖清单」。
//!
//! 口径（docs/research-agents.md §6.3）：`max_steps` / `max_wall_time` / `max_tokens`
//! 三个上限都要有（0 = 该项不限）；到顶**暂停并交付**（jina 的 reserve-then-degrade 思路），
//! 而不是「失败」或「无限跑」。
//!
//! 成本口径（用户定调 2026-10-11）：**token 不设上限，完成任务为先**——上下文长度
//! 靠压缩内容控制（工具结果只回预览、全文落盘工作区），不靠熔断省钱。墙钟是
//! 防挂死的最后防线，不是成本手段。
//!
//! 分工：
//! - 检索执行用**软上限**（[`Budget::investigate`]，留 15% 给合成阶段）；
//! - 其余阶段进门前用**硬上限**检查（已经到顶就跳过，不叫新轮）；
//! - 熔断发生后，未完成的 step 全部记 `blocked`（原因写清），并由交付阶段逐条列出。

use std::time::Instant;

use cos::session::{Session, SessionEventData};

/// 三个上限（0 = 该项不限）。
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// 检索执行的 step 轮数上限。
    pub max_steps: u32,
    /// 全程墙钟上限（秒）。
    pub max_wall_secs: u64,
    /// 全程 token 上限（input + output）。
    pub max_tokens: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_steps: 24,
            // 防挂死的最后防线（不是成本手段）。12 条研究子问题的慢跑实测 2 小时不够，
            // 默认给 6 小时；0 = 不限（CLI --max-wall-secs 0）。合成阶段不受它拦。
            max_wall_secs: 21600,
            // token 不设上限（用户定调 2026-10-11：完成任务为先；
            // 上下文长度靠压缩内容控制——如 fetch_source 只回预览、全文落盘）
            max_tokens: 0,
        }
    }
}

impl Budget {
    /// 检索执行的软上限：留 15% 给合成阶段（reserve-then-degrade）。
    pub fn investigate(&self) -> Self {
        Self {
            max_steps: self.max_steps,
            max_wall_secs: reserve(self.max_wall_secs),
            max_tokens: reserve(self.max_tokens),
        }
    }

    /// 熔断检查：任一上限到顶即返回说明（None = 还能跑）。
    pub fn breach(&self, steps: u32, elapsed_secs: u64, tokens: u64) -> Option<String> {
        if self.max_steps > 0 && steps >= self.max_steps {
            return Some(format!("步数到顶（{steps}/{}）", self.max_steps));
        }
        if self.max_wall_secs > 0 && elapsed_secs >= self.max_wall_secs {
            return Some(format!(
                "墙钟到顶（{elapsed_secs}s/{}s）",
                self.max_wall_secs
            ));
        }
        if self.max_tokens > 0 && tokens >= self.max_tokens {
            return Some(format!("token 到顶（约 {tokens}/{}）", self.max_tokens));
        }
        None
    }
}

/// 保留 85%（0 保持 0 = 不限）。
fn reserve(limit: u64) -> u64 {
    if limit == 0 {
        0
    } else {
        limit * 85 / 100
    }
}

/// 运行期计量：起步时刻 + 已跑的检索轮数 + 各阶段会话累计 token。
pub(super) struct BudgetTracker {
    started: Instant,
    steps: u32,
    tokens: u64,
}

impl BudgetTracker {
    /// 起表。
    pub(super) fn new() -> Self {
        Self {
            started: Instant::now(),
            steps: 0,
            tokens: 0,
        }
    }

    /// 记一轮检索执行。
    pub(super) fn count_step(&mut self) {
        self.steps += 1;
    }

    /// 记一段会话的 token 用量（拆会话后按阶段/步骤累加，熔断口径仍是全程）。
    pub(super) fn add_tokens(&mut self, tokens: u64) {
        self.tokens += tokens;
    }

    /// 已用 token（各阶段会话累加）。
    pub(super) fn tokens(&self) -> u64 {
        self.tokens
    }

    /// 已跑步数。
    pub(super) fn steps(&self) -> u32 {
        self.steps
    }

    /// 起步至今的秒数。
    pub(super) fn elapsed_secs(&self) -> u64 {
        self.started.elapsed().as_secs()
    }
}

impl Default for BudgetTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// 会话已用 token（input + output；适配器没报 usage 的轮次不计）。
pub(super) fn session_tokens(session: &Session) -> u64 {
    session
        .events()
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::AssistantMessage { usage, .. } => *usage,
            _ => None,
        })
        .map(|usage| usage.input_tokens + usage.output_tokens)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breach_reports_the_first_limit_hit() {
        let budget = Budget {
            max_steps: 3,
            max_wall_secs: 100,
            max_tokens: 1000,
        };
        assert!(budget.breach(2, 99, 999).is_none(), "未到顶不熔断");
        let steps = budget.breach(3, 0, 0).unwrap();
        assert!(steps.contains("步数到顶"), "{steps}");
        let wall = budget.breach(0, 100, 0).unwrap();
        assert!(wall.contains("墙钟到顶"), "{wall}");
        let tokens = budget.breach(0, 0, 1000).unwrap();
        assert!(tokens.contains("token 到顶"), "{tokens}");
    }

    #[test]
    fn zero_limits_disable_the_check() {
        let budget = Budget {
            max_steps: 0,
            max_wall_secs: 0,
            max_tokens: 0,
        };
        assert!(budget.breach(999, 999_999, 999_999_999).is_none());
    }

    #[test]
    fn investigate_keeps_reserve_for_synthesis() {
        let budget = Budget {
            max_steps: 10,
            max_wall_secs: 1000,
            max_tokens: 10_000,
        };
        let soft = budget.investigate();
        assert_eq!(soft.max_steps, 10, "步数不缩放");
        assert_eq!(soft.max_wall_secs, 850);
        assert_eq!(soft.max_tokens, 8500);
    }
}
