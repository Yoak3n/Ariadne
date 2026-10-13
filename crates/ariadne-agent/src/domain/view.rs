//! 状态视图接缝：`view_tree` 要看领域状态，但领域类型在 pipeline 侧。
//!
//! 反向依赖是不允许的（领域层 → 能力层是单向的），所以这里只声明**能力层需要的形状**，
//! 由领域层实现。这样「看状态」的渲染逻辑（怎么组织给模型看的文本）留在能力层，
//! 「状态从哪来」（11 张表、Snapshot）留在领域层。

/// 一个节点在 `view_tree` 眼里的样子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeView {
    /// 节点行 id。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 深度（根为 1）。
    pub depth: i64,
    /// 生命周期。
    pub lifecycle: String,
    /// 依据等级。
    pub evidence_grade: String,
}

/// 一个来源在 `view_tree` 眼里的样子。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceView {
    /// 标题。
    pub title: String,
}

/// 学习状态视图：`view_tree` 只经这个接缝取数（实现留在领域层）。
pub trait DomainView: Send + Sync {
    /// 图上是否一个节点都没有。
    fn is_empty(&self) -> bool;

    /// 一级分支（深度 1 的节点），按呈现序。
    fn roots(&self) -> Vec<NodeView>;

    /// `id` 的直接子节点。
    fn children(&self, id: &str) -> Vec<NodeView>;

    /// 按节点名或 id 找节点。
    fn find(&self, key: &str) -> Option<NodeView>;

    /// 全部可用来源。
    fn sources(&self) -> Vec<SourceView>;

    /// 挂在 `node_id` 上的卡片概念名。
    ///
    /// 返回所有权（不是借用）：全景图要在快照之上叠加本轮内存增量，
    /// 借用会逼实现把锁住的内容泄出去。
    fn cards_of(&self, node_id: &str) -> Vec<String>;

    /// 挂在 `node_id` 上的术语：`(术语名, 未接触的前置名)`。
    fn terms_of(&self, node_id: &str) -> Vec<(String, Vec<String>)>;

    /// `node_id` 上未解决的待补说明（同 [`DomainView::cards_of`]：返回所有权）。
    fn pending_of(&self, node_id: &str) -> Vec<String>;
}
