//! 主干对话的输入/产物形状（从 `turn.rs` 拆出；`turn.rs` 只留一轮实现）。

use std::path::PathBuf;

use crate::chat::reference::ReferenceBlock;
use crate::run::{ActivitySink, DeltaSink, LlmSettings};

/// 一轮对话的输入。
pub struct ChatRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 会话目录（每领域一个 `session.jsonl`）。
    pub session_dir: PathBuf,
    /// 用户这一轮说的话（术语追问时留空，见 [`ChatRequest::ask_term`]）。
    pub message: String,
    /// 用户引用的材料：选段 / 文件 + 行区间 / URL。只进模型视野，不建卡。
    pub references: Vec<ReferenceBlock>,
    /// 在哪条支线里说（`None` = 主干）。
    pub branch: Option<String>,
    /// 术语追问：给出术语名即为一轮自动提问。
    ///
    /// 可见的问题由 [`term_ask::question`] 组装（`message` 此时不用），
    /// 「落一张卡」的本轮要求由 [`term_ask::requirement`] 追加在状态摘要末尾。
    pub ask_term: Option<String>,
    /// LLM 设置。
    pub llm: LlmSettings,
    /// 正文增量出口（桌面端转成 `chat://delta` 事件；`None` = 不转，CLI 就是这条）。
    pub on_delta: Option<DeltaSink>,
    /// 过程活动出口（桌面端转成 `chat://activity`：思考增量 + 工具往返；
    /// `None` = 不转，CLI 就是这条）。只在生成期上屏，轮末由投影接手。
    pub on_activity: Option<ActivitySink>,
    /// 本地配置路径（加载 `[search]` / `[browser]` / `[shell]` 设置；`None` = 缺省查找）。
    pub config_path: Option<String>,
    /// 命令审批接线（桌面端弹窗 / CLI 自动决议；`None` = 不挂 `run_command`）。
    pub approval: Option<crate::run::approval::ApprovalContext>,
    /// 同轮续跑：失败恢复时接着这一轮跑（不新开 turn）。
    ///
    /// 调用方（`chat::section` 的重试）负责先摘掉会话尾部 `turn/end`；本层只把
    /// 轮号交给驱动器。
    pub resume_turn: Option<u32>,
    /// 取消通道：界面点「停止」时置 `true`，本轮调 `Agent::cancel` 收束。
    pub cancel: Option<tokio::sync::watch::Receiver<bool>>,
}

/// 一轮对话的结果（含沉淀计数，用于验收「四张表有可指认的更新」）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatTurn {
    /// 模型回复正文。
    pub reply: String,
    /// 本轮落下的卡片数。
    pub cards: usize,
    /// 被落卡门槛拒收的次数（审计痕迹）。
    pub rejections: usize,
    /// 本轮记下的待补项数。
    pub pending: usize,
    /// 本轮登记/更新的术语数（设计 5.7「术语表随聊更新」）。
    pub terms: usize,
    /// 工具轨迹（人读）。
    pub tool_trace: Vec<String>,
    /// 本轮注入的状态摘要（调试与前端展示用）。
    pub digest: String,
    /// 本轮会话文件路径。
    pub session_path: String,
    /// 本轮说话所在的分支（`None` = 主干）。
    pub branch: Option<String>,
    /// 本轮注入了几条已折叠支线的摘要（回流主干视野的那一段）。
    pub folded: usize,
    /// 会话不变量违规数（正常应为 0）。
    pub violations: usize,
    /// 本轮轮号（会话内全局单调；读不回会话日志时为 `None`）。
    ///
    /// 前端发完一轮要能聚焦新出现的轮卡片（ADR-0008），所以这里把轮号带出去——
    /// 轮号由驱动器分配，不能靠「上一轮 + 1」推。
    pub turn: Option<u32>,
    /// 会话日志读不动时的降级说明（此时从空会话开始）。
    pub session_warning: Option<String>,
    /// 库级拒收触发的自动纠正轮数（0 = 没发生；上限 1，防打转）。
    pub corrections: usize,
    /// 阶段错误（如空正文、模型报错），无则 None。
    pub error: Option<String>,
}

impl ChatTurn {
    /// 四张表是否本轮有可指认的更新（设计验收口诀）。
    pub fn has_sediment(&self) -> bool {
        self.cards > 0 || self.pending > 0 || self.terms > 0
    }
}
