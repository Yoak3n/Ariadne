//! 交付面配置与读侧封装。
//!
//! 库路径 / 会话目录 / LLM 设置与 `src-tauri/src/config/` 同口径——分支期先本地镜像
//! （根 `[workspace.dependencies]` 是 dev 未提交改动文件的策略已成过去，但 config/
//! 抽成共享 crate 属于替换收尾的一部分，届时两份并一份）；读取口径复用管线 crate
//! 的 `StateDb` / `branch::session_turns`，与 CLI `inspect` 同源，避免两端漂移。

use std::path::{Path, PathBuf};

use ariadne_pipeline::chat::branch;
use ariadne_pipeline::chat::tree::SessionNode;
use ariadne_pipeline::check::CheckLog;
use ariadne_pipeline::db::{DomainRow, MaterialRow, Snapshot, StateDb};
use ariadne_pipeline::run::{slugify_domain, LlmArgs, LlmSettings, DEFAULT_CONFIG_FILE};

/// 应用数据目录（与桌面端同源：`<data_dir>/ariadne`）。
pub(crate) fn app_data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("ariadne")
}

/// 学习状态库路径：`<data_dir>/ariadne/state.db`。
pub(crate) fn state_db_path() -> PathBuf {
    app_data_dir().join("state.db")
}

/// 课程会话日志目录：与状态库同目录的 `chat-<slug>/`；老原始名在场时回退。
pub(crate) fn chat_session_dir(db_path: &Path, domain: &str) -> PathBuf {
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let slugged = base.join(format!("chat-{}", slugify_domain(domain)));
    if slugged.exists() {
        return slugged;
    }
    legacy_path(base, "chat-", "", domain).unwrap_or(slugged)
}

/// 配置文件候选（仓库根两处 + 应用数据目录），与桌面端同一查找顺序。
// 随线②动作（发消息 / 术语追问）接线启用；暂未走到。
#[allow(dead_code)]
pub(crate) fn config_candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from(DEFAULT_CONFIG_FILE),
        PathBuf::from("..").join(DEFAULT_CONFIG_FILE),
        app_data_dir().join(DEFAULT_CONFIG_FILE),
    ]
}

/// 主干对话的 LLM 设置；缺 key 时错误里给全找过的路径。
// 随线②动作接线启用；暂未走到。
#[allow(dead_code)]
pub(crate) fn chat_llm_settings() -> Result<LlmSettings, String> {
    let candidates = config_candidates();
    let found = candidates.iter().find(|p| p.exists());
    LlmSettings::resolve(LlmArgs {
        config: found.map(|p| p.to_string_lossy().to_string()),
        ..Default::default()
    })
    .map_err(|e| {
        let tried = candidates
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("、");
        format!("{e}（已查找：{tried}）")
    })
}

/// 打开状态库；库不存在自动建（首次打开不该被 CLI 挡住），父目录先建出来。
pub(crate) fn open_db(path: &Path) -> Result<StateDb, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建状态库目录 {} 失败: {e}", parent.display()))?;
        }
    }
    StateDb::open(path)
}

/// 全部领域（按创建时间倒序）。
pub(crate) fn domains(path: &Path) -> Result<Vec<DomainRow>, String> {
    open_db(path)?.list_domains()
}

/// 最近一次登记的领域行。
pub(crate) fn latest_domain(path: &Path) -> Result<DomainRow, String> {
    domains(path)?
        .into_iter()
        .next()
        .ok_or_else(|| "库中还没有任何领域".to_string())
}

/// 一个领域的完整快照（11 表概览 + 节点 / 边 / 卡 / 术语 / 路径过程）。
// 随资料抽屉（11 表读侧）接入启用；暂未走到。
#[allow(dead_code)]
pub(crate) fn snapshot(path: &Path, domain_id: &str) -> Result<Snapshot, String> {
    open_db(path)?.snapshot(domain_id)
}

/// 会话树投影（含轮）：分支与轮两种节点，子分支挂在它分叉的那一轮下。
pub(crate) fn session_tree(path: &Path, domain: &str) -> Result<SessionNode, String> {
    branch::session_turns(&chat_session_dir(path, domain), domain)
}

/// 当前位置节点的材料（node_source × source）。
pub(crate) fn materials_of_node(
    path: &Path,
    _domain_id: &str,
    node_id: &str,
) -> Result<Vec<MaterialRow>, String> {
    open_db(path)?.materials_of_node(node_id)
}

/// 材料正文：按「研究工作区 + 相对路径」解析后整读。
pub(crate) fn material_text(
    db_path: &Path,
    domain: &str,
    course_dir: Option<&str>,
    source_path: &str,
) -> Result<String, String> {
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let paths = ariadne_pipeline::run::resolve_course_paths(
        base,
        domain,
        course_dir.map(std::path::Path::new),
    );
    let full = paths.fs_root.join(paths.material_path(source_path));
    std::fs::read_to_string(&full).map_err(|e| format!("读材料失败 {}: {e}", full.display()))
}

/// 一次会话视图的载入：领域 + 会话树。IO 全在这里，视图层只拿结果。
pub(crate) struct ConversationLoad {
    pub domain: Option<DomainRow>,
    pub tree: Result<SessionNode, String>,
}

pub(crate) fn load_conversation() -> ConversationLoad {
    let db_path = state_db_path();
    match latest_domain(&db_path) {
        Ok(domain) => {
            let tree = session_tree(&db_path, &domain.name);
            ConversationLoad {
                domain: Some(domain),
                tree,
            }
        }
        Err(e) => ConversationLoad {
            domain: None,
            tree: Err(e),
        },
    }
}

/// 费曼检查事实源：与状态库同目录的 `check-<slug>.jsonl`；老原始名在场时回退。
pub(crate) fn check_log_path(db_path: &Path, domain: &str) -> PathBuf {
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let slugged = base.join(format!("check-{}.jsonl", slugify_domain(domain)));
    if slugged.exists() {
        return slugged;
    }
    legacy_path(base, "check-", ".jsonl", domain).unwrap_or(slugged)
}

/// 整份检查历史（旧 → 新）；文件不存在 = 空历史，不算错。
pub(crate) fn check_history(db_path: &Path, domain: &str) -> Vec<CheckLog> {
    let path = check_log_path(db_path, domain);
    ariadne_pipeline::check::read_all(&path).unwrap_or_default()
}

/// 老版本用原始课程键拼文件名；只在「键安全 + 路径在场」时回退（与桌面端同一条）。
fn legacy_path(base: &Path, prefix: &str, suffix: &str, domain: &str) -> Option<PathBuf> {
    if domain.is_empty()
        || domain.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || domain.contains("..")
        || domain.chars().any(char::is_control)
    {
        return None;
    }
    let path = base.join(format!("{prefix}{domain}{suffix}"));
    path.exists().then_some(path)
}
