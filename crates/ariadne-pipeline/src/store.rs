//! 卡片仓储（MVP 骨架：内存实现；SQLite 落库按 `docs/db-schema.sql`）。

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// 卡片记录（工具层写入；creator = 系统事实）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardRecord {
    /// 概念名。
    pub concept: String,
    /// 一句话表述（用户自己的话）。
    pub one_line: String,
    /// 挂载节点。
    pub anchor_node: String,
    /// 沉淀来源三类（初始生成 / 提问沉淀 / 用户编写）。
    pub origin: String,
    /// 落卡理由三类（新概念 / 用户标记 / 可复用结论）。
    pub reason: String,
    /// creator：角色（系统写入，模型自称不算）。
    pub creator_role: String,
    /// creator：turn（系统写入）。
    pub creator_turn: u32,
}

/// 卡片仓储接缝（内存实现先跑通门槛逻辑；SQLite 实现接 schema，接口不变）。
#[derive(Default)]
pub struct CardStore {
    cards: Mutex<Vec<CardRecord>>,
}

impl CardStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 查重门槛：是否已有同概念卡。
    pub fn has_concept(&self, concept: &str) -> bool {
        self.cards
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.concept == concept)
    }

    /// 追加一张卡（调用方须先过查重门槛）。
    pub fn insert(&self, card: CardRecord) {
        self.cards.lock().unwrap().push(card);
    }

    /// 当前卡片数（验收计数用）。
    pub fn len(&self) -> usize {
        self.cards.lock().unwrap().len()
    }

    /// 当前全部卡片快照（落库用）。
    pub fn list(&self) -> Vec<CardRecord> {
        self.cards.lock().unwrap().clone()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
