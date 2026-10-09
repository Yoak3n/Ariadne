//! 本轮判定的仓储：工具写入，编排层读。
//!
//! 一轮只收一次（第二次提交被拒）；被拒的尝试也留痕——和落卡门槛同一条道理，
//! 事后要能分清「没提交」与「提交被拦」。
//!
//! 读法是**取走**（`take` drain，重复取为空）：判定落库一次即消费，防重复落库 / 重复上报。
//! 两族约定见 [`crate::domain`] 的模块说明。

use std::sync::Mutex;

use super::contract::Verdict;

/// 本轮判定的仓储：工具写入，编排层读。
///
/// 一轮只收一次（第二次提交被拒）；被拒的尝试也留痕——和落卡门槛同一条道理，
/// 事后要能分清「没提交」与「提交被拦」。
#[derive(Default)]
pub struct VerdictStore {
    /// 已收到的判定。
    slot: Mutex<Option<Verdict>>,
    /// 被拒尝试的留痕（`CODE: 明细`）。
    rejections: Mutex<Vec<String>>,
}

impl VerdictStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 收下判定；本轮已收过则返回 `false`。
    pub fn submit(&self, verdict: Verdict) -> bool {
        let mut slot = self.slot.lock().unwrap();
        if slot.is_some() {
            return false;
        }
        *slot = Some(verdict);
        true
    }

    /// 记录一次拒收（审计）。
    pub fn record_rejection(&self, code: &str, detail: &str) {
        self.rejections
            .lock()
            .unwrap()
            .push(format!("{code}: {detail}"));
    }

    /// 被拒尝试（落行为信号用）。
    pub fn rejections(&self) -> Vec<String> {
        self.rejections.lock().unwrap().clone()
    }

    /// 取出本轮判定（`None` = 模型压根没调工具，或已被取走）。
    ///
    /// **取走语义**：取一次就没了（编排层一轮只取一次），重复取为空——防重复落库。
    pub fn take(&self) -> Option<Verdict> {
        self.slot.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict_of(text: &str) -> Verdict {
        Verdict {
            verdict: text.to_string(),
            covered: Vec::new(),
            missing: Vec::new(),
            wrong: Vec::new(),
            advice: None,
        }
    }

    /// 取走语义：第一次拿到，第二次为空（否则重复 flush 会把同一份判定落两遍）。
    #[test]
    fn take_is_drain() {
        let store = VerdictStore::new();
        assert!(store.take().is_none(), "没提交过就是 None");
        assert!(store.submit(verdict_of("讲清了")));
        assert_eq!(store.take().unwrap().verdict, "讲清了");
        assert!(store.take().is_none(), "取走即消费，重复取为空");
    }

    /// 一轮只收一次：第二次提交被拒，先到的不被覆盖。
    #[test]
    fn second_submission_is_rejected() {
        let store = VerdictStore::new();
        assert!(store.submit(verdict_of("讲清了")));
        assert!(!store.submit(verdict_of("差一点")));
        assert_eq!(store.take().unwrap().verdict, "讲清了");
    }
}
