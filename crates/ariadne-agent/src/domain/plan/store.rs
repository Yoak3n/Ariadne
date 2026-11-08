//! 计划仓储：工具写、编排层读（与落卡同一授权切面——工具里不摸数据库）。
//!
//! 读法是**取走**（`take_*` drain，重复取为空）：计划一次性落库、收尾逐步消费，
//! 取走即防重复落库 / 重复上报。两族约定见 [`crate::domain`] 的模块说明。

use std::sync::Mutex;

use super::contract::{PlanSubmission, StepClose};

/// 本轮计划收集：提交的计划 + 逐条收尾 + 门槛拒收留痕。
#[derive(Default)]
pub struct PlanStore {
    submission: Mutex<Option<PlanSubmission>>,
    closes: Mutex<Vec<StepClose>>,
    rejections: Mutex<Vec<String>>,
    /// 当前正在执行的 step（编排层每轮设一次；`close_step` 只允许收它）。
    current_step: Mutex<Option<String>>,
}

impl PlanStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记下一次计划提交（同一轮内后来的覆盖先前的）。
    pub fn submit(&self, plan: PlanSubmission) {
        *self.submission.lock().unwrap() = Some(plan);
    }

    /// 取走提交的计划（编排层 flush 用；take 语义防重复落库）。
    pub fn take_submission(&self) -> Option<PlanSubmission> {
        self.submission.lock().unwrap().take()
    }

    /// 编排层设置当前 step（每轮一次；续跑重新拾起时也会重设）。
    pub fn set_current_step(&self, step_id: &str) {
        *self.current_step.lock().unwrap() = Some(step_id.to_string());
    }

    /// 当前 step id（`close_step` 门槛用；没有当前 step 时为 None）。
    pub fn current_step(&self) -> Option<String> {
        self.current_step.lock().unwrap().clone()
    }

    /// 清掉当前 step（检索循环结束 / 出错时）。
    pub fn clear_current_step(&self) {
        *self.current_step.lock().unwrap() = None;
    }

    /// 记下一次收尾。
    pub fn close(&self, close: StepClose) {
        self.closes.lock().unwrap().push(close);
    }

    /// 取走全部收尾（编排层 flush 用）。
    pub fn take_closes(&self) -> Vec<StepClose> {
        self.closes.lock().unwrap().drain(..).collect()
    }

    /// 拒收留痕（门槛不只在落下的产物上可见，被拦的尝试同样要可见）。
    pub fn record_rejection(&self, message: impl Into<String>) {
        self.rejections.lock().unwrap().push(message.into());
    }

    /// 全部拒收记录（克隆；测试与查看用）。
    pub fn rejections(&self) -> Vec<String> {
        self.rejections.lock().unwrap().clone()
    }

    /// 取走全部拒收记录（编排层 flush 用；take 语义防重复上报）。
    pub fn take_rejections(&self) -> Vec<String> {
        self.rejections.lock().unwrap().drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::contract::PlanStep;
    use super::*;

    /// 取走语义：取一次就空了，重复取为空——flush 因此不会把同一份数据落两遍。
    #[test]
    fn take_accessors_are_drain() {
        let store = PlanStore::new();
        store.submit(PlanSubmission {
            steps: vec![PlanStep {
                question: "什么是闭包".into(),
                search_hint: None,
                target_grade: None,
            }],
        });
        store.close(StepClose {
            step_id: "stp_1".into(),
            status: "completed".into(),
            result: "拿到官方文档".into(),
        });
        store.record_rejection("计划条数越界");

        assert!(store.take_submission().is_some());
        assert!(store.take_submission().is_none(), "取走即消费");
        assert_eq!(store.take_closes().len(), 1);
        assert!(store.take_closes().is_empty());
        assert_eq!(store.take_rejections().len(), 1);
        assert!(store.take_rejections().is_empty());
    }

    #[test]
    fn current_step_is_set_and_cleared() {
        let store = PlanStore::new();
        assert!(store.current_step().is_none());
        store.set_current_step("stp_1");
        assert_eq!(store.current_step().as_deref(), Some("stp_1"));
        store.clear_current_step();
        assert!(store.current_step().is_none());
    }
}
