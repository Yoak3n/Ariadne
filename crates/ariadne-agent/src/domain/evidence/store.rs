//! 本轮抓取台账的仓储：`fetch_source` 工具写，编排层读。
//!
//! 与 [`crate::domain::verdict::store`] 同形：工具只收集、编排层落库。
//! 被拒的抓取（HTTP 失败 / 命中反爬页）也留痕——事后要能分清
//! 「没想引来源」与「引了但抓不到」。
//!
//! 读法是**只读快照**（`list()` / `find_by_url()` 可重复读、不取走）：同轮既要落库又要报数，
//! 子 agent 的台账还要被复制进父台账。两族约定见 [`crate::domain`] 的模块说明。

use std::sync::Mutex;

use super::contract::{normalize_url, FetchRecord};

/// 抓取台账：本轮真正抓到过的页面。
#[derive(Default)]
pub struct EvidenceStore {
    /// 台账条目（按抓取顺序）。
    records: Mutex<Vec<FetchRecord>>,
    /// 被拒尝试的留痕（`CODE: 明细`）。
    rejections: Mutex<Vec<String>>,
}

impl EvidenceStore {
    /// 新建空台账。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记一条抓取；同一个 URL（归一化后）只留最新的一条。
    pub fn record(&self, record: FetchRecord) {
        let mut records = self.records.lock().unwrap();
        let keys = record.keys();
        records.retain(|old| !old.keys().iter().any(|key| keys.contains(key)));
        records.push(record);
    }

    /// 记录一次被拒的抓取（审计用）。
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

    /// 台账快照（落库用）。
    pub fn list(&self) -> Vec<FetchRecord> {
        self.records.lock().unwrap().clone()
    }

    /// 按 URL 反查（请求 URL 或最终 URL 任一命中）。
    pub fn find_by_url(&self, url: &str) -> Option<FetchRecord> {
        let key = normalize_url(url);
        self.records
            .lock()
            .unwrap()
            .iter()
            .find(|record| record.keys().contains(&key))
            .cloned()
    }

    /// 台账条数。
    pub fn len(&self) -> usize {
        self.records.lock().unwrap().len()
    }

    /// 台账是否为空。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(url: &str, hash: &str) -> FetchRecord {
        FetchRecord {
            requested: url.to_string(),
            url: url.to_string(),
            title: String::new(),
            content_hash: hash.to_string(),
            snippet: String::new(),
            chars: 0,
            truncated: false,
        }
    }

    #[test]
    fn same_url_keeps_latest_and_finds_by_either_form() {
        let store = EvidenceStore::new();
        store.record(record("https://example.com/a", "h1"));
        store.record(record("https://example.com/a/", "h2"));
        assert_eq!(store.len(), 1, "同一 URL 只留最新一条");
        assert_eq!(
            store
                .find_by_url("https://example.com/a#x")
                .unwrap()
                .content_hash,
            "h2"
        );
    }

    #[test]
    fn redirect_target_is_also_a_key() {
        let store = EvidenceStore::new();
        let mut rec = record("https://example.com/start", "h1");
        rec.url = "https://example.com/final".to_string();
        store.record(rec);
        assert!(store.find_by_url("https://example.com/final").is_some());
        assert!(store.find_by_url("https://example.com/start").is_some());
        assert!(store.find_by_url("https://example.com/other").is_none());
    }

    #[test]
    fn rejections_are_kept() {
        let store = EvidenceStore::new();
        store.record_rejection("FETCH", "HTTP 403");
        assert_eq!(store.rejections(), vec!["FETCH: HTTP 403".to_string()]);
        assert!(store.is_empty());
    }
}
