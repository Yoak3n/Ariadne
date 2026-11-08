//! 图谱仓储：工具写、编排层读（与 plan / chapter 同一授权切面——工具里不摸数据库）。
//!
//! 分批提交按 id 合并；`finish_graph` 标记「可以校验落库」；编排层 `take` 取走
//! 后自己跑结构校验 / 证据门槛 / 落库。取走即清空——打回重做时下一版从空开始，
//! 模型必须重新提交完整图谱。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::contract::{validate_batch, GraphSubmission};

/// 一轮构建的图谱收集器。
#[derive(Default)]
pub struct GraphStore {
    submission: Mutex<GraphSubmission>,
    finished: AtomicBool,
}

impl GraphStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 合并一批提交；节点 / 来源 id 跨批次必须唯一。
    pub fn submit(&self, batch: GraphSubmission) -> Result<(), String> {
        validate_batch(&batch)?;
        let mut inner = self.submission.lock().unwrap();
        for node in &batch.nodes {
            if inner.nodes.iter().any(|existing| existing.id == node.id) {
                return Err(format!("节点 id 重复：{}（跨批次必须唯一）", node.id));
            }
        }
        for source in &batch.sources {
            if inner
                .sources
                .iter()
                .any(|existing| existing.id == source.id)
            {
                return Err(format!("来源 id 重复：{}（跨批次必须唯一）", source.id));
            }
        }
        inner.nodes.extend(batch.nodes);
        inner.edges.extend(batch.edges);
        inner.terms.extend(batch.terms);
        inner.sources.extend(batch.sources);
        inner.path.extend(batch.path);
        inner.path_entries.extend(batch.path_entries);
        Ok(())
    }

    /// 标记提交完成（至少要有一个节点）；编排层随后做完整校验。
    pub fn finish(&self) -> Result<(), String> {
        let inner = self.submission.lock().unwrap();
        if inner.nodes.is_empty() {
            return Err("还没有提交任何节点：先调用 submit_graph".to_string());
        }
        drop(inner);
        self.finished.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// 是否已调用 `finish_graph`。
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }

    /// 当前进度（工具结果里回给模型，作为「已收多少」的确认）。
    pub fn counts(&self) -> String {
        let inner = self.submission.lock().unwrap();
        format!(
            "节点 {} / 边 {} / 术语 {} / 来源 {} / 路径 {} / 路径记录 {}",
            inner.nodes.len(),
            inner.edges.len(),
            inner.terms.len(),
            inner.sources.len(),
            inner.path.len(),
            inner.path_entries.len()
        )
    }

    /// 取走完整提交（编排层 flush 用）；取走即清空并复位 finished（打回重做从空开始）。
    pub fn take(&self) -> GraphSubmission {
        self.finished.store(false, Ordering::SeqCst);
        std::mem::take(&mut *self.submission.lock().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str) -> serde_json::Value {
        serde_json::json!({ "id": id, "label": format!("节点{id}"), "evidence": "属推断待验" })
    }

    fn batch(value: serde_json::Value) -> GraphSubmission {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn batches_merge_and_duplicate_ids_are_rejected() {
        let store = GraphStore::new();
        store
            .submit(batch(serde_json::json!({ "nodes": [node("n1")] })))
            .unwrap();
        store
            .submit(batch(serde_json::json!({ "nodes": [node("n2")] })))
            .unwrap();
        let err = store
            .submit(batch(serde_json::json!({ "nodes": [node("n1")] })))
            .unwrap_err();
        assert!(err.contains("重复"));
        assert!(store.counts().contains("节点 2"));
    }

    #[test]
    fn finish_requires_a_node_and_take_drains() {
        let store = GraphStore::new();
        assert!(store.finish().is_err());
        store
            .submit(batch(serde_json::json!({ "nodes": [node("n1")] })))
            .unwrap();
        store.finish().unwrap();
        assert!(store.is_finished());
        let taken = store.take();
        assert_eq!(taken.nodes.len(), 1);
        assert!(!store.is_finished(), "取走后应复位，下一版从头提交");
        assert!(store.counts().contains("节点 0"));
    }
}
