//! 框架草稿仓储：工具写、编排层读（取走即消费）。

use std::sync::Mutex;

use super::contract::FrameworkDraft;

/// 本轮框架草稿收集 + 门槛拒收留痕。
#[derive(Default)]
pub struct FrameworkDraftStore {
    draft: Mutex<Option<FrameworkDraft>>,
    rejections: Mutex<Vec<String>>,
}

impl FrameworkDraftStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记下一次提交（同轮后来的覆盖先前的）。
    pub fn submit(&self, draft: FrameworkDraft) {
        *self.draft.lock().unwrap() = Some(draft);
    }

    /// 取走草稿（编排层落文件用；取走即空）。
    pub fn take(&self) -> Option<FrameworkDraft> {
        self.draft.lock().unwrap().take()
    }

    /// 是否已经收下过。
    pub fn has_draft(&self) -> bool {
        self.draft.lock().unwrap().is_some()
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
    use super::super::contract::{DraftNode, FrameworkDraft};
    use super::*;

    #[test]
    fn take_drains_and_rejections_are_kept() {
        let store = FrameworkDraftStore::new();
        store.submit(FrameworkDraft {
            title: "课程".into(),
            root: DraftNode {
                label: "根".into(),
                children: vec![],
            },
            notes: String::new(),
        });
        assert!(store.has_draft());
        assert_eq!(store.take().unwrap().title, "课程");
        assert!(!store.has_draft());

        store.record_rejection("空根");
        assert_eq!(store.take_rejections(), vec!["空根".to_string()]);
    }
}
