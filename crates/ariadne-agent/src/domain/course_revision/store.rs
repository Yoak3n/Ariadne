//! 课程修订仓储：工具写、编排层读；一个修订轮只收一份改动清单。
//!
//! 与 `graph` / `chapter` 同一授权切面：工具里不摸数据库，编排层 `take()` 后
//! 先干跑（事务内应用 + 整图校验 + 回滚），用户确认后再真正落库。

use std::sync::Mutex;

use super::contract::CourseRevisionSubmission;
use super::validate::validate_submission;

/// 一轮修订的改动清单收集器。
#[derive(Default)]
pub struct CourseRevisionStore {
    submission: Mutex<Option<CourseRevisionSubmission>>,
    rejections: Mutex<Vec<String>>,
}

impl CourseRevisionStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 收下一份改动清单；一个修订轮只收一份（重复提交会被拒，避免模型反复改口）。
    pub fn submit(&self, submission: CourseRevisionSubmission) -> Result<(), String> {
        validate_submission(&submission)?;
        let mut slot = self.submission.lock().unwrap();
        if slot.is_some() {
            return Err("本轮已经提交过改动清单；要改请让用户重新发起修订".to_string());
        }
        *slot = Some(submission);
        Ok(())
    }

    /// 记录一次被拦下的提交（编排层把它落成行为信号 / 回显）。
    pub fn record_rejection(&self, message: impl Into<String>) {
        self.rejections.lock().unwrap().push(message.into());
    }

    /// 取走改动清单（取走即空）。
    pub fn take(&self) -> Option<CourseRevisionSubmission> {
        self.submission.lock().unwrap().take()
    }

    /// 是否已经收下过（编排层判断「模型没调工具」）。
    pub fn has_submission(&self) -> bool {
        self.submission.lock().unwrap().is_some()
    }

    /// 取走被拦下的提交理由。
    pub fn take_rejections(&self) -> Vec<String> {
        std::mem::take(&mut *self.rejections.lock().unwrap())
    }

    /// 当前进度（工具结果回给模型）。
    pub fn counts(&self) -> String {
        let slot = self.submission.lock().unwrap();
        match slot.as_ref() {
            Some(s) => format!(
                "加 {} / 移 {} / 改名 {} / 撤下 {} / 边 {} / 规格 {}",
                s.add_nodes.len(),
                s.move_nodes.len(),
                s.rename_nodes.len(),
                s.retire_nodes.len(),
                s.add_edges.len(),
                s.specs.len()
            ),
            None => "还没有改动".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::course_revision::contract::NewNode;

    fn submission(label: &str) -> CourseRevisionSubmission {
        let mut s = CourseRevisionSubmission::default();
        s.add_nodes.push(NewNode {
            label: label.into(),
            parent: "根".into(),
            placement: "last".into(),
            reference: None,
            evidence: "属推断待验".into(),
            summary: None,
            sources: Vec::new(),
            reason: "测试".into(),
        });
        s
    }

    #[test]
    fn one_submission_per_round_and_take_drains() {
        let store = CourseRevisionStore::new();
        store.submit(submission("导论")).unwrap();
        assert!(store.has_submission());
        assert!(store.submit(submission("第二节")).is_err(), "一轮只收一份");

        let taken = store.take().expect("应取到改动清单");
        assert_eq!(taken.add_nodes.len(), 1);
        assert!(!store.has_submission());
        assert!(store.take().is_none());
    }

    #[test]
    fn invalid_submission_is_rejected_and_reasons_are_kept() {
        let store = CourseRevisionStore::new();
        let mut bad = submission("导论");
        bad.add_nodes[0].evidence = "A".into();
        assert!(store.submit(bad).is_err());
        assert!(!store.has_submission());

        store.record_rejection("证据等级不对");
        assert_eq!(store.take_rejections(), vec!["证据等级不对".to_string()]);
        assert!(store.take_rejections().is_empty(), "取走即空");
    }
}
