//! 分章规格仓储：工具写、编排层读（与落卡/计划同一授权切面）。
//!
//! 读法是**取走**（`take_*` drain，重复取为空）：落库一次即消费，防重复落库 / 重复上报。
//! 两族约定见 [`crate::domain`] 的模块说明。

use std::sync::Mutex;

use super::contract::ChapterSpec;

/// 本轮分章规格收集 + 门槛拒收留痕。
#[derive(Default)]
pub struct ChapterSpecStore {
    specs: Mutex<Vec<ChapterSpec>>,
    rejections: Mutex<Vec<String>>,
}

impl ChapterSpecStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记下一批规格（同轮多批追加；落库时按 node_id 幂等 upsert）。
    pub fn accept(&self, specs: Vec<ChapterSpec>) {
        self.specs.lock().unwrap().extend(specs);
    }

    /// 取走全部规格（编排层 flush 用；take 语义防重复落库）。
    pub fn take_specs(&self) -> Vec<ChapterSpec> {
        self.specs.lock().unwrap().drain(..).collect()
    }

    /// 拒收留痕（被拦的尝试同样要可见）。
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
