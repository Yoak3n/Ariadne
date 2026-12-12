//! 学习需求 brief 仓储：工具写、编排层读（取走即消费）。

use std::sync::Mutex;

use super::contract::LearningBrief;

/// 本轮 brief 收集 + 门槛拒收留痕。
#[derive(Default)]
pub struct BriefStore {
    brief: Mutex<Option<LearningBrief>>,
    rejections: Mutex<Vec<String>>,
}

impl BriefStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记下一次提交（同轮后来的覆盖先前的）。
    pub fn submit(&self, brief: LearningBrief) {
        *self.brief.lock().unwrap() = Some(brief);
    }

    /// 取走 brief（编排层落文件用；取走即空）。
    pub fn take(&self) -> Option<LearningBrief> {
        self.brief.lock().unwrap().take()
    }

    /// 是否已经收下过（编排层判断「模型没调工具」）。
    pub fn has_brief(&self) -> bool {
        self.brief.lock().unwrap().is_some()
    }

    /// 拒收留痕。
    pub fn record_rejection(&self, message: impl Into<String>) {
        self.rejections.lock().unwrap().push(message.into());
    }

    /// 取走全部拒收记录。
    pub fn take_rejections(&self) -> Vec<String> {
        self.rejections.lock().unwrap().drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::contract::LearningBrief;
    use super::*;

    #[test]
    fn take_drains_and_rejections_are_kept() {
        let store = BriefStore::new();
        store.submit(LearningBrief {
            goal: "学会".into(),
            ..Default::default()
        });
        assert!(store.has_brief());
        assert_eq!(store.take().unwrap().goal, "学会");
        assert!(!store.has_brief());

        store.record_rejection("缺 goal");
        assert_eq!(store.take_rejections(), vec!["缺 goal".to_string()]);
        assert!(store.take_rejections().is_empty());
    }
}
