//! 计划仓储：工具写、编排层读（与落卡同一授权切面——工具里不摸数据库）。

use std::sync::Mutex;

use super::contract::{PlanSubmission, StepClose};

/// 本轮计划收集：提交的计划 + 逐条收尾 + 门槛拒收留痕。
#[derive(Default)]
pub struct PlanStore {
    submission: Mutex<Option<PlanSubmission>>,
    closes: Mutex<Vec<StepClose>>,
    rejections: Mutex<Vec<String>>,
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
