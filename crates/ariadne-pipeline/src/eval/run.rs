//! 评测运行器（P5）：逐条 query 跑管线 → 采指标 →（可选）rubric 评分 → 报告 + 对照。
//!
//! 产物：`<out>/eval-<时间戳>/<题 id>/`（会话 / 研究笔记 / 库）+ `report.json`。
//! `--baseline <report.json>` 给出与基线（如单 agent）每条的差值——这就是
//! 「与 P1 基线有可比数字」的落点。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::grade::{self, GradeReport};
use super::metrics::{self, QueryMetrics};
use super::set::{self, EvalQuery, QueryKind};
use crate::db::StateDb;
use crate::research::{self, Budget, Params};
use crate::run::emit_note;
use crate::run::slugify_domain;
use crate::run::LlmArgs;
use crate::run::LlmSettings;

/// 评测运行参数（CLI 只负责映射）。
pub struct EvalParams {
    /// 评测集路径（`None` = 内置迷你集）。
    pub set: Option<String>,
    /// 报告输出目录（缺省 `runs/eval`）。
    pub out: Option<String>,
    /// 只跑前 N 条（冒烟）。
    pub limit: Option<usize>,
    /// `true` = 单 agent 基线（不挂 `spawn_research`）。
    pub no_fanout: bool,
    /// rubric 评分（多一次独立 LLM 调用）。
    pub grade: bool,
    /// 对照基线报告（JSON；给出每条差值）。
    pub baseline: Option<String>,
    /// LLM 设置（与 generate 同参）。
    pub llm: LlmArgs,
}

/// 一条 query 的评测结果。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QueryReport {
    /// 题 id。
    pub id: String,
    /// 领域名。
    pub domain: String,
    /// 题目类型（real / holdout）。
    pub kind: String,
    /// 阶段指标。
    pub metrics: QueryMetrics,
    /// rubric 评分（没开评分时 None）。
    pub grade: Option<GradeReport>,
    /// 运行错误（跑挂了也留一条记录，不中断整批）。
    pub error: Option<String>,
}

/// 整批报告（可回读：`--baseline` 对照要反序列化）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EvalReport {
    /// 集合名。
    pub set: String,
    /// 是否单 agent 基线（无 fan-out）。
    pub no_fanout: bool,
    /// 每条结果。
    pub queries: Vec<QueryReport>,
}

/// 跑一批评测。
pub async fn run(params: EvalParams) -> Result<(), cos::AppError> {
    let set = match &params.set {
        Some(path) => set::load_set(Path::new(path)).map_err(cos::AppError::Other)?,
        None => set::builtin().map_err(cos::AppError::Other)?,
    };
    let out_root = params
        .out
        .clone()
        .unwrap_or_else(|| "runs/eval".to_string());
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let out_dir = PathBuf::from(&out_root).join(format!("eval-{stamp}"));
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| cos::AppError::Other(format!("建输出目录失败: {e}")))?;

    // LLM 设置先解析一次：批里任一条能跑通即代表 key 有效；配错当场失败（不静默）。
    let settings = LlmSettings::resolve(params.llm.clone()).map_err(cos::AppError::Other)?;
    let grading_adapter: Arc<dyn cos::llm::LlmAdapter> =
        settings.build_resilient_adapter("eval-grade");

    let queries: Vec<EvalQuery> = set
        .query
        .iter()
        .take(params.limit.unwrap_or(usize::MAX))
        .cloned()
        .collect();
    emit_note(
        "eval",
        format!(
            "评测开始：{} 条（{}；{}）",
            queries.len(),
            set.name,
            if params.no_fanout {
                "单 agent 基线"
            } else {
                "fan-out"
            }
        ),
    );

    let mut reports = Vec::new();
    for query in queries {
        let label = format!("[{}]", query.id);
        emit_note("eval", format!("{label} 跑管线：{}", query.query));
        let work_dir = out_dir.join(&query.id);
        std::fs::create_dir_all(&work_dir)
            .map_err(|e| cos::AppError::Other(format!("建题目录失败: {e}")))?;
        let started = std::time::Instant::now();
        let run_result = research::run(Params {
            domain: query.domain.clone(),
            domain_id: None,
            brief: None,
            ask: None,
            live: true,
            resume: false,
            regrow: false,
            db: None,
            budget: Budget::default(),
            work_dir: Some(work_dir.display().to_string()),
            llm: params.llm.clone(),
            fanout: !params.no_fanout,
            references: Vec::new(),
            course_dir: None,
            cancel: None,
        })
        .await;
        let wall_secs = started.elapsed().as_secs();

        let mut report = QueryReport {
            id: query.id.clone(),
            domain: query.domain.clone(),
            kind: match query.kind {
                QueryKind::Real => "real".to_string(),
                QueryKind::Holdout => "holdout".to_string(),
            },
            metrics: QueryMetrics {
                wall_secs,
                ..Default::default()
            },
            grade: None,
            error: None,
        };
        match run_result {
            Ok(()) => {
                // 与 research::run 的缺省路径同式：库单文件、会话按 slug（重建同一路径取指标）
                let db_path = work_dir.join("state.db");
                match StateDb::open(&db_path) {
                    Ok(db) => {
                        let domain_id = db
                            .find_domain_id(&query.domain)
                            .map_err(cos::AppError::Other)?
                            .ok_or_else(|| cos::AppError::Other("领域行缺失".to_string()))?;
                        let session_path = work_dir
                            .join(format!("session-{}.jsonl", slugify_domain(&query.domain)));
                        report.metrics =
                            metrics::collect(&db, &domain_id, &session_path, wall_secs)
                                .map_err(cos::AppError::Other)?;
                        if params.grade {
                            match grade_one(
                                &db,
                                &domain_id,
                                &grading_adapter,
                                &settings.model,
                                &query.id,
                            )
                            .await
                            {
                                Ok(graded) => report.grade = Some(graded),
                                Err(error) => {
                                    emit_note("eval", format!("{label} 评分失败: {error}"));
                                }
                            }
                        }
                    }
                    Err(error) => report.error = Some(format!("打开库失败: {error}")),
                }
            }
            Err(error) => report.error = Some(error.to_string()),
        }
        emit_note(
            "eval",
            format!(
                "{label} 完成：节点 {} / 规格 {} / 步骤 {}/{} / 引用 支持 {}/{} / token {} / {}s",
                report.metrics.nodes,
                report.metrics.specs,
                report.metrics.steps_completed,
                report.metrics.steps_total,
                report.metrics.citations_supported,
                report.metrics.nodes,
                report.metrics.tokens,
                report.metrics.wall_secs
            ),
        );
        reports.push(report);
    }

    let report = EvalReport {
        set: set.name.clone(),
        no_fanout: params.no_fanout,
        queries: reports,
    };
    write_report(&out_dir, &report, params.baseline.as_deref())?;
    emit_note(
        "eval",
        format!("评测报告：{}", out_dir.join("report.json").display()),
    );
    Ok(())
}

/// 评一条 query（独立上下文的评分员）。
async fn grade_one(
    db: &StateDb,
    domain_id: &str,
    adapter: &Arc<dyn cos::llm::LlmAdapter>,
    model: &str,
    query_id: &str,
) -> Result<GradeReport, String> {
    let digest = grade::outline_digest(db, domain_id, 6000)?;
    grade::grade(
        adapter.clone(),
        model,
        &digest,
        &format!("eval-grade-{query_id}"),
    )
    .await
}

/// 写报告（并在有基线时打印/写入每条差值）。
fn write_report(
    out_dir: &Path,
    report: &EvalReport,
    baseline: Option<&str>,
) -> Result<(), cos::AppError> {
    let text = serde_json::to_string_pretty(report)
        .map_err(|e| cos::AppError::Other(format!("报告序列化失败: {e}")))?;
    std::fs::write(out_dir.join("report.json"), text)
        .map_err(|e| cos::AppError::Other(format!("报告写盘失败: {e}")))?;

    if let Some(baseline_path) = baseline {
        let base_text = std::fs::read_to_string(baseline_path)
            .map_err(|e| cos::AppError::Other(format!("基线读不动（{baseline_path}）: {e}")))?;
        let base: EvalReport = serde_json::from_str(&base_text)
            .map_err(|e| cos::AppError::Other(format!("基线解析失败: {e}")))?;
        emit_note("eval", format!("与基线对照（{}）：", baseline_path));
        for current in &report.queries {
            let Some(before) = base.queries.iter().find(|q| q.id == current.id) else {
                continue;
            };
            emit_note(
                "eval",
                format!(
                    "[{}] 节点 {:+} / 步骤完成 {:+} / 引用支持 {:+} / token {:+} / 墙钟 {:+}s",
                    current.id,
                    current.metrics.nodes as i64 - before.metrics.nodes as i64,
                    current.metrics.steps_completed as i64 - before.metrics.steps_completed as i64,
                    current.metrics.citations_supported as i64
                        - before.metrics.citations_supported as i64,
                    current.metrics.tokens as i64 - before.metrics.tokens as i64,
                    current.metrics.wall_secs as i64 - before.metrics.wall_secs as i64,
                ),
            );
        }
    }
    Ok(())
}
