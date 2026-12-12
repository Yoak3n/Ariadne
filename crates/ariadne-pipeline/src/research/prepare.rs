//! 线① 的输入准备：库 / 课程目录 / LLM 设置 / 检索与浏览器 / 工作区 / 参考资料。
//!
//! 从 run.rs 拆出（拆分后 run.rs 只管阶段循环与落库）：这里只把一次 run 需要的
//! 「运行环境与输入」备齐——不跑阶段、不建 agent、不碰阶段会话。

use std::path::PathBuf;

use ariadne_agent::tools::web::search::SearchConfig;
use ariadne_agent::tools::web::Renderer;

use super::references::{self, ReferenceEntry, ReferenceInput};
use super::resume::resolve_domain;
use super::settle;
use super::title::{fallback_course_title, http_source};
use crate::db::{StateDb, UserSource};
use crate::run::emit_note;
use crate::run::{LlmArgs, LlmSettings};

/// 准备输入（`Params` 里属于「环境」的那一半）。
pub(super) struct PrepareInput {
    pub domain: String,
    /// 直接指定领域行 id（种子 / 续跑 / 补齐）；空 = 按 `domain` + `resume` 解析。
    pub domain_id: Option<String>,
    pub resume: bool,
    pub db: Option<String>,
    pub work_dir: Option<String>,
    pub course_dir: Option<PathBuf>,
    pub references: Vec<ReferenceInput>,
    pub llm: LlmArgs,
}

/// 准备好的运行环境与输入（run.rs 的阶段循环直接用）。
pub(super) struct Prepared {
    /// 产物目录（绝对化后）。
    pub work_dir: String,
    /// 文件名安全键（会话目录 / 适配器 session id 用）。
    pub slug: String,
    /// 状态库路径。
    pub db_path: PathBuf,
    /// 已打开的状态库。
    pub state_db: StateDb,
    /// 领域行 id。
    pub domain_id: String,
    /// 课程显示名（续跑沿用；新跑先兜底、消歧后再推断）。
    pub course_title: String,
    /// LLM 设置（适配器从这里建）。
    pub settings: LlmSettings,
    /// 检索后端（None = 不挂 web_search）。
    pub search: Option<SearchConfig>,
    /// 无头浏览器渲染器（None = 纯 HTTP 抓取）。
    pub renderer: Option<Renderer>,
    /// 研究笔记工作区。
    pub workspace: String,
    /// fs 工具根。
    pub fs_root: String,
    /// 用户参考资料（已摄取）。
    pub references: Vec<ReferenceEntry>,
}

/// 备齐一次真跑的输入；任何一步 IO / 配置错误都直接失败（不静默降级）。
pub(super) async fn prepare(input: PrepareInput) -> Result<Prepared, cos::AppError> {
    let PrepareInput {
        domain,
        domain_id,
        resume,
        db,
        work_dir,
        course_dir,
        references: reference_inputs,
        llm,
    } = input;

    let work_dir = work_dir.unwrap_or_else(|| "runs".to_string());
    std::fs::create_dir_all(&work_dir)
        .map_err(|e| cos::AppError::Other(format!("创建产物目录 {work_dir} 失败: {e}")))?;
    // 绝对化：材料路径会写进任务消息交给 fs 工具，相对路径会被工具根二次拼接。
    let work_dir = std::fs::canonicalize(&work_dir)
        .map(|path| path.display().to_string())
        .unwrap_or(work_dir);
    // 文件名一律用 slug（防注入 + 免引号）；领域名本身保持原样进 DB 与提示词
    let slug = crate::run::slugify_domain(&domain);

    // 学习状态库（schema 投影：11 张业务表 + 研究计划两表）；单库多领域，领域在库内分行
    let db_path = PathBuf::from(db.unwrap_or_else(|| format!("{work_dir}/state.db")));
    let state_db = StateDb::open(&db_path).map_err(cos::AppError::Other)?;
    let domain_id = match domain_id {
        Some(id) => {
            if state_db
                .domain_name(&id)
                .map_err(cos::AppError::Other)?
                .is_none()
            {
                return Err(cos::AppError::Other(format!("领域行不存在：{id}")));
            }
            emit_note("assemble", format!("按指定领域行运行：{id}"));
            id
        }
        None => resolve_domain(&state_db, &domain, resume)?,
    };
    emit_note(
        "assemble",
        format!(
            "学习状态库就绪：{}（domain {domain_id}）",
            db_path.display()
        ),
    );

    // 课程目录：参数优先；没传就沿用库里已有的（续跑 / 桌面端 chat / check 都靠它定位）。
    let course_dir = match course_dir {
        Some(dir) => {
            let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
            let value = dir.to_string_lossy().into_owned();
            state_db
                .set_domain_course_dir(&domain_id, Some(&value))
                .map_err(cos::AppError::Other)?;
            emit_note("assemble", format!("课程目录：{value}"));
            Some(dir)
        }
        None => state_db
            .domain_course_dir(&domain_id)
            .map_err(cos::AppError::Other)?
            .map(PathBuf::from),
    };

    // 课程显示名：续跑沿用已推断的 title；新跑先用需求首行兜底，消歧阶段再由 agent 推断。
    let course_title = if resume {
        state_db
            .domain_name(&domain_id)
            .map_err(cos::AppError::Other)?
            .unwrap_or_else(|| domain.clone())
    } else {
        fallback_course_title(&domain)
    };

    // 真跑：LLM 设置（key 来自参数或本地配置文件，不走环境变量）
    let settings = LlmSettings::resolve(llm.clone()).map_err(cos::AppError::Other)?;
    emit_note(
        "assemble",
        format!(
            "LLM 就绪：{} @ {}（key 已解析，不输出）",
            settings.model, settings.base_url
        ),
    );

    // 检索后端：没有 `[search]` 表就不挂 `web_search`——没配置就是没这个能力
    let search = crate::run::load_search(llm.config.as_deref()).map_err(cos::AppError::Other)?;
    match &search {
        Some(config) => emit_note(
            "assemble",
            format!(
                "检索后端：{} @ {}（缺省 {} 条）",
                config.backend.id(),
                config.base_url,
                config.max_results
            ),
        ),
        None => emit_note(
            "assemble",
            "未配置检索后端：本轮不挂 web_search，检索阶段退回「标注待联网核验」口径\
             （在 ariadne.local.toml 写 [search] 表即可开启）",
        ),
    }

    // 无头浏览器渲染：没有 `[browser]` 表就不启用（纯 HTTP 抓取）；配了则
    // fetch_source / crawl 先经真实浏览器渲染（JS 页面可读、懒加载触发）。
    // 浏览器二进制不在场 = 启动即报错（Renderer::new 在这里就检查）。
    let renderer = crate::run::load_browser(llm.config.as_deref())
        .map_err(cos::AppError::Other)?
        .map(|config| Renderer::new(&config))
        .transpose()
        .map_err(cos::AppError::Other)?;
    if renderer.is_some() {
        emit_note(
            "assemble",
            "已启用无头浏览器渲染：JS 页面先渲染再抽取正文\
             （在 ariadne.local.toml 写 [browser] 表即可开启）",
        );
    }

    // 研究笔记工作区：fs 工具的路径围栏（长任务的上下文靠「落盘 + 按需回读」）。
    // 有课程目录时资料放进 `<course_dir>/.ariadne/`，fs 根是课程目录（源码与材料同根）；
    // 没有时沿用旧的 `<work_dir>/research-<slug>`，两者合一。
    let paths = crate::run::resolve_course_paths(
        std::path::Path::new(&work_dir),
        &domain,
        course_dir.as_deref(),
    );
    let workspace = paths.research.display().to_string();
    let fs_root = paths.fs_root.display().to_string();
    std::fs::create_dir_all(&workspace)
        .map_err(|e| cos::AppError::Other(format!("创建研究笔记工作区 {workspace} 失败: {e}")))?;

    // 续跑恢复：旧版只在 run 收尾落台账，中途停掉会留下「sources/ 有文件、库没来源」；
    // 从落盘文件头重建 URL + 指纹，Build 的证据门槛才认得这些真抓过的页。
    if resume {
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let recovered = settle::recover_workspace_sources(
            &state_db,
            &domain_id,
            std::path::Path::new(&workspace),
            &now,
        )
        .map_err(cos::AppError::Other)?;
        if recovered > 0 {
            emit_note(
                "assemble",
                format!("续跑恢复抓取来源 {recovered} 条（来自工作区 sources/）"),
            );
        }
    }

    // 用户参考资料：**先解析**（网页抓取 / PDF 抽取 / OCR / 视频说明），再进生成。
    // 可读资料落成 user 来源（带内容指纹），证据门槛据此允许标【锚定】；
    // 不可读媒体只进索引，明确告诉 agent「读不到」。
    let entries = references::ingest(std::path::Path::new(&workspace), &reference_inputs, resume)
        .await
        .map_err(cos::AppError::Other)?;
    if !entries.is_empty() {
        let readable = entries.iter().filter(|entry| entry.readable).count();
        emit_note(
            "assemble",
            format!(
                "用户参考资料 {} 份（可读 {} 份；索引 references/index.md）",
                entries.len(),
                readable
            ),
        );
        let seeds: Vec<UserSource> = entries
            .iter()
            .filter(|entry| entry.readable)
            .map(|entry| UserSource {
                title: entry.title.clone(),
                url: http_source(&entry.source),
                path: Some(entry.file.clone()),
                content_hash: entry.content_hash.clone(),
                snippet: entry.snippet.clone(),
            })
            .collect();
        let written = state_db
            .persist_user_sources(&domain_id, &seeds)
            .map_err(cos::AppError::Other)?;
        if written > 0 {
            emit_note(
                "assemble",
                format!("参考资料落 source 表 {written} 条（imported_by=user，可作锚定依据）"),
            );
        }
        if entries.iter().any(|entry| entry.primary) {
            match super::textbook::primary(&entries) {
                Some(primary) => emit_note(
                    "assemble",
                    format!(
                        "主教材：《{}》（取材来源；能对上章节的节点带 locator；大纲按学习者起点排）",
                        primary.title
                    ),
                ),
                None => emit_note(
                    "assemble",
                    "标记了主教材但正文不可读：退回主题图模式（材料仍进索引）",
                ),
            }
        }
    }

    Ok(Prepared {
        work_dir,
        slug,
        db_path,
        state_db,
        domain_id,
        course_title,
        settings,
        search,
        renderer,
        workspace,
        fs_root,
        references: entries,
    })
}
