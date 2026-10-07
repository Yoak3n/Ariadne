//! 本轮判定的仓储：工具写入，编排层读。
//!
//! 一轮只收一次（第二次提交被拒）；被拒的尝试也留痕——和落卡门槛同一条道理，
//! 事后要能分清「没提交」与「提交被拦」。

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

    /// 取出本轮判定（`None` = 模型压根没调工具）。
    pub fn take(&self) -> Option<Verdict> {
        self.slot.lock().unwrap().clone()
    }
}
