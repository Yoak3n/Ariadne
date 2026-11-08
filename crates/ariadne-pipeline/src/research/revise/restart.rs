//! 重开课程：归档旧会话 + 清当前位置与学习状态；图谱 / 规格 / 卡片 / 术语都不动。

use std::path::Path;

use serde::Serialize;

use crate::chat::session;
use crate::db::StateDb;

/// 一次重开的结果。
#[derive(Debug, Clone, Serialize)]
pub struct RestartReport {
    /// 归档后的会话文件（没有旧会话时为 None）。
    pub archived_session: Option<String>,
    /// 被重置为「待补」的节点数。
    pub nodes_reset: usize,
    /// 重开后的当前位置（行 id；没有可讲的节时为 None）。
    pub current_node_id: Option<String>,
}

/// 重开课程：旧 `session.jsonl` 归档，所有节点回 `待补`，位置指向
/// `start_node`（给了就用）或阅读序第一节。
pub fn restart_course(
    db: &StateDb,
    domain_id: &str,
    chat_dir: &Path,
    start_node: Option<&str>,
) -> Result<RestartReport, String> {
    if db.domain_name(domain_id)?.is_none() {
        return Err(format!("状态库里没有领域行 {domain_id}"));
    }
    // 先解析 / 校验起点，再归档：起点无效时不能把旧会话先挪走。
    let tx = db.transaction()?;
    let current = match start_node {
        Some(key) => Some(StateDb::resolve_node_on(&tx, domain_id, key)?),
        None => StateDb::first_section_on(&tx, domain_id)?,
    };
    if let Some(node_id) = &current {
        if StateDb::node_depth_on(&tx, node_id)? < 2 {
            return Err("重开的起点必须是一节（不能是根节点）".to_string());
        }
    }

    // 归档失败就回滚事务（旧会话还在，用户可重试）。
    let archived = session::archive_session(chat_dir)?;
    let nodes_reset = StateDb::reset_lifecycles_on(&tx, domain_id)?;
    match &current {
        Some(node_id) => StateDb::set_current_node_on(&tx, domain_id, node_id)?,
        None => StateDb::clear_current_node_on(&tx, domain_id)?,
    }
    tx.commit().map_err(|e| format!("提交重开事务失败: {e}"))?;

    Ok(RestartReport {
        archived_session: archived.map(|path| path.display().to_string()),
        nodes_reset,
        current_node_id: current,
    })
}
