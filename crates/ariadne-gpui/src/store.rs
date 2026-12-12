//! 交付面配置与读侧封装。
//!
//! 库路径 / 会话目录 / LLM 设置目前在本 crate 本地实现（分支期镜像，config/ 抽成
//! 共享 crate 属于替换收尾的一部分）；读取口径复用管线 crate 的 `StateDb` /
//! `branch::session_turns`，与 CLI `inspect` 同源，避免两端漂移。

use std::path::{Path, PathBuf};

use ariadne_pipeline::chat::branch;
use ariadne_pipeline::chat::section_log;
use ariadne_pipeline::chat::tree::SessionNode;
use ariadne_pipeline::check::CheckLog;
use ariadne_pipeline::db::{
    ChapterSpecRow, DomainRow, MaterialRow, SeedReport, Snapshot, StateDb, TermMentionRow, Trash,
};
use ariadne_pipeline::research::FrameworkDraft;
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

/// 「上次选中的课程」标记文件（与状态库同目录）。
fn last_domain_path() -> PathBuf {
    app_data_dir().join("last-domain")
}

/// 上次选中的课程行 id；文件不存在 = 没有记录（首启回落最新那门）。
pub(crate) fn read_last_domain() -> Option<String> {
    std::fs::read_to_string(last_domain_path())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 记住当前课程；写失败不影响使用（与 web 版 localStorage 被禁同口径）。
pub(crate) fn write_last_domain(domain_id: &str) {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("last-domain"), domain_id);
}

/// 清掉「上次选中」标记（删掉的就是上次那门时用）。
pub(crate) fn clear_last_domain() {
    let _ = std::fs::remove_file(last_domain_path());
}

/// 全权模式标记：文件存在 = 开（命令不再逐条确认）。
fn full_access_path() -> PathBuf {
    app_data_dir().join("full-access")
}

/// 全权模式是否开启（缺省关）。写不动 / 读不到都按关处理。
pub(crate) fn read_full_access() -> bool {
    full_access_path().exists()
}

/// 记下全权模式；写失败不影响使用（与上次课程标记同口径）。
pub(crate) fn write_full_access(on: bool) {
    let path = full_access_path();
    if on {
        let _ = std::fs::create_dir_all(app_data_dir());
        let _ = std::fs::write(&path, "on");
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

/// 删除一门课程：库行（事务硬删）+ 应用私有文件。
///
/// 文件按需求名共用：还有同名课程行时只删这一行、保留文件；查同名失败也保守保留。
pub(crate) fn delete_course(domain: &DomainRow) -> Result<(), String> {
    let db_path = state_db_path();
    if !db_path.exists() {
        return Err(format!("状态库不存在：{}", db_path.display()));
    }
    let db = open_db(&db_path)?;
    let row = db
        .domain_row(&domain.id)?
        .ok_or_else(|| format!("库里没有课程行 {}", domain.id))?;
    let course_dir = row
        .course_dir
        .as_deref()
        .filter(|dir| !dir.trim().is_empty())
        .map(Path::new);
    let artifacts = ariadne_pipeline::run::course_artifacts(&db_path, &row.name, course_dir);

    db.delete_domain(&domain.id)?;
    if read_last_domain().as_deref() == Some(row.id.as_str()) {
        clear_last_domain();
    }

    // 查同名行失败时保守保留文件：库行已经删了，宁可留几个文件也不要误伤另一门课。
    if !matches!(db.find_domain_id(&row.name), Ok(None)) {
        return Ok(());
    }
    remove_artifacts(&artifacts);
    Ok(())
}

/// 逐条删文件/目录；不存在不算错，其余失败留一行 stderr（与桌面端「日志告警但继续」同口径）。
fn remove_artifacts(artifacts: &[PathBuf]) {
    for path in artifacts {
        let result = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        match result {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("[delete] 删除 {} 失败: {e}", path.display()),
        }
    }
}

/// 一个领域的完整快照（11 表概览 + 节点 / 边 / 卡 / 术语 / 路径过程）。
// 随资料抽屉（11 表读侧）接入启用；暂未走到。
#[allow(dead_code)]
pub(crate) fn snapshot(path: &Path, domain_id: &str) -> Result<Snapshot, String> {
    open_db(path)?.snapshot(domain_id)
}

/// 资料抽屉一次载入：快照 + 术语提及。
///
/// 提及是派生数据（读侧重算），失败不该让抽屉整体打不开——降级为空并留一行日志。
pub(crate) struct StateViewData {
    /// 节点 / 边 / 卡 / 术语 / 路径过程。
    pub snapshot: Snapshot,
    /// 术语在结构文本里的出现位置。
    pub mentions: Vec<TermMentionRow>,
}

/// 读资料抽屉需要的一整套数据（一次开库）。
pub(crate) fn state_view_data(path: &Path, domain_id: &str) -> Result<StateViewData, String> {
    let db = open_db(path)?;
    let snapshot = db.snapshot(domain_id)?;
    let mentions = db.term_mentions(domain_id).unwrap_or_else(|error| {
        eprintln!("[state] 读术语提及失败（降级为空）: {error}");
        Vec::new()
    });
    Ok(StateViewData { snapshot, mentions })
}

/// 生成工作台载入的一门课：快照 + 规格 + 澄清产物。
pub(crate) struct WorkspaceData {
    /// 节点 / 边 / 来源。
    pub snapshot: Snapshot,
    /// 分章规格。
    pub specs: Vec<ChapterSpecRow>,
    /// 澄清 brief（Markdown）。
    pub brief: Option<String>,
    /// 澄清框架草稿。
    pub draft: Option<FrameworkDraft>,
    /// 澄清聊天记录（Markdown）。
    pub grill_md: Option<String>,
}

/// 生成工作台读侧：库 + `sessions/<slug>/` 下的 brief / draft / grill。
pub(crate) fn workspace_data(
    db_path: &Path,
    domain_row: &DomainRow,
) -> Result<WorkspaceData, String> {
    let db = open_db(db_path)?;
    let snapshot = db.snapshot(&domain_row.id)?;
    let specs = db.list_chapter_specs(&domain_row.id)?;
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let dir = ariadne_pipeline::run::course_sessions_dir(base, &domain_row.name);
    let brief = std::fs::read_to_string(dir.join("brief.md")).ok();
    let draft = std::fs::read_to_string(dir.join("draft.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<FrameworkDraft>(&text).ok());
    let grill_md = std::fs::read_to_string(dir.join("grill.md")).ok();
    Ok(WorkspaceData {
        snapshot,
        specs,
        brief,
        draft,
        grill_md,
    })
}

/// 新建用户节点（手搭 / 复核画布）。
pub(crate) fn add_node(
    db_path: &Path,
    domain_id: &str,
    label: &str,
    parent_id: Option<&str>,
    before: Option<&str>,
) -> Result<String, String> {
    open_db(db_path)?.add_node(domain_id, label, parent_id, "属推断待验", before)
}

/// 重命名节点。
pub(crate) fn rename_node(db_path: &Path, node_id: &str, label: &str) -> Result<(), String> {
    open_db(db_path)?.rename_node(node_id, label)
}

/// 改挂载。
pub(crate) fn reparent_node(
    db_path: &Path,
    node_id: &str,
    parent_id: Option<&str>,
) -> Result<(), String> {
    open_db(db_path)?.reparent_node(node_id, parent_id)
}

/// 同级上移 / 下移。
pub(crate) fn move_sibling(db_path: &Path, node_id: &str, up: bool) -> Result<bool, String> {
    open_db(db_path)?.move_sibling(node_id, if up { "up" } else { "down" })
}

/// 拖拽落位（可跨父）。
pub(crate) fn move_node(
    db_path: &Path,
    node_id: &str,
    parent_id: &str,
    before: Option<&str>,
) -> Result<(), String> {
    open_db(db_path)?.move_node(node_id, parent_id, before)
}

/// 撤下节点（可恢复）。
pub(crate) fn retire_node(db_path: &Path, node_id: &str, reason: &str) -> Result<(), String> {
    open_db(db_path)?.retire_node(node_id, reason)
}

/// 恢复撤下的节点。
pub(crate) fn restore_node(db_path: &Path, node_id: &str) -> Result<bool, String> {
    open_db(db_path)?.restore_node(node_id)
}

/// 一门课的回收站（节点 + 卡片）。
pub(crate) fn trash(db_path: &Path, domain_id: &str) -> Result<Trash, String> {
    open_db(db_path)?.trash(domain_id)
}

/// 应用一份课程修订方案（写前备份由管线做）。
pub(crate) fn apply_revision(
    db_path: &Path,
    domain_id: &str,
    submission: &ariadne_pipeline::research::CourseRevisionSubmission,
    backup_dir: &Path,
) -> Result<ariadne_pipeline::research::RevisionApplied, String> {
    let db = open_db(db_path)?;
    let (applied, _) =
        ariadne_pipeline::research::apply_revision(&db, domain_id, submission, backup_dir, false)?;
    Ok(applied)
}

/// 提问卡发出时先落问题（进程中途死掉，重启还能看到当时问的是什么）。
pub(crate) fn append_grill_question(
    db_path: &Path,
    domain: &str,
    question: &str,
) -> Result<(), String> {
    append_grill_section(db_path, domain, "助手", question)
}

/// 用户回答后落答案。
pub(crate) fn append_grill_answer(
    db_path: &Path,
    domain: &str,
    answer: &str,
) -> Result<(), String> {
    append_grill_section(db_path, domain, "用户", answer)
}

fn append_grill_section(
    db_path: &Path,
    domain: &str,
    role: &str,
    text: &str,
) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(());
    }
    let base = db_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let dir = ariadne_pipeline::run::course_sessions_dir(base, domain);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("创建澄清目录失败（{}）: {e}", dir.display()))?;
    let path = dir.join("grill.md");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("打开 grill.md 失败: {e}"))?;
    use std::io::Write;
    writeln!(file, "\n## {role}\n{text}").map_err(|e| format!("写 grill.md 失败: {e}"))
}

/// 保存用户正在编辑的框架草稿（重启后可恢复）。
pub(crate) fn save_draft(
    db_path: &Path,
    domain: &str,
    draft: &FrameworkDraft,
) -> Result<(), String> {
    let base = db_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let dir = ariadne_pipeline::run::course_sessions_dir(base, domain);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("创建草稿目录失败（{}）: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(draft).map_err(|e| format!("草稿序列化失败: {e}"))?;
    std::fs::write(dir.join("draft.json"), json).map_err(|e| format!("写 draft.json 失败: {e}"))?;
    std::fs::write(dir.join("draft.md"), draft.to_outline_text())
        .map_err(|e| format!("写 draft.md 失败: {e}"))
}

/// 一个领域的全部分章规格。
pub(crate) fn specs(db_path: &Path, domain_id: &str) -> Result<Vec<ChapterSpecRow>, String> {
    open_db(db_path)?.list_chapter_specs(domain_id)
}

/// 把用户框架写成新课程的种子图。
pub(crate) fn seed_framework(
    db_path: &Path,
    domain: &str,
    title: &str,
    draft: &FrameworkDraft,
) -> Result<SeedReport, String> {
    open_db(db_path)?.seed_framework(domain, title, draft)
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

/// 一门课程的会话载入：领域 + 会话树 + 当前位置 / 轮→章。
/// IO 全在这里，视图层只拿结果。
pub(crate) struct ConversationLoad {
    pub domain: DomainRow,
    pub tree: Result<SessionNode, String>,
    /// 当前位置面包屑 + 轮号 → 所属章（画布分隔线用）。
    pub position: crate::course_map::Position,
}

pub(crate) fn load_conversation(domain: DomainRow) -> ConversationLoad {
    let db_path = state_db_path();
    let tree = session_tree(&db_path, &domain.name);
    let position = snapshot(&db_path, &domain.id)
        .map(|snap| {
            let map = crate::course_map::CourseMap::from_snapshot(&snap);
            let turns =
                section_log::load(&chat_session_dir(&db_path, &domain.name)).unwrap_or_default();
            map.position(snap.current_node_id.as_deref(), &turns)
        })
        .unwrap_or_default();
    ConversationLoad {
        domain,
        tree,
        position,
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
