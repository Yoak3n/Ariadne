//! `import`：把外部图谱 JSON 灌进状态库（手写基准就地入库，不接 LLM）。
//!
//! 与 [`super::generate`] 只差图谱从哪来：那边从模型回复的 ```json 块里抠，
//! 这边从文件读。因此**落库路径完全复用**——工具层结构校验
//! （[`ariadne_pipeline::graph::validate`]）→ `StateDb::insert_graph`；校验不过整块拒收，
//! 半成品绝不进库（手写基准走这条，见 `fixtures/golden/*.graph.json`）。

use super::ImportArgs;
use ariadne_pipeline::calibration::Calibration;
use ariadne_pipeline::db::StateDb;
use ariadne_pipeline::graph::{validate, GraphSpec};
use ariadne_pipeline::output::emit;
use ariadne_pipeline::pipeline::PipelineEvent;
use ariadne_pipeline::report::emit_report;

/// 读文件 → 结构校验 → 落库 → 报告。
pub(super) fn run(args: ImportArgs) -> Result<(), cos::AppError> {
    let ImportArgs {
        domain,
        graph,
        db,
        purpose,
        level,
        budget,
    } = args;
    let db_path = db.unwrap_or_else(|| format!("runs/state-{domain}.db"));
    let calibration = Calibration::from_parts(purpose, level, budget);

    let spec = load(&graph)?;
    let violations = validate(&spec);
    if !violations.is_empty() {
        for violation in &violations {
            note("import", format!("结构校验违规: {violation}"));
        }
        return Err(cos::AppError::Other(format!(
            "结构校验未通过（{} 条），整块拒收、未落库",
            violations.len()
        )));
    }

    let path = std::path::Path::new(&db_path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| cos::AppError::Other(format!("创建 {} 失败: {e}", parent.display())))?;
    }

    let db = StateDb::open(path).map_err(cos::AppError::Other)?;
    let domain_id = db
        .ensure_domain(&domain, &calibration.to_json())
        .map_err(cos::AppError::Other)?;
    note(
        "import",
        format!("学习状态库: {db_path}（domain {domain_id}）"),
    );
    note("import", format!("校准三参数：{}", calibration.to_line()));

    let done = db
        .insert_graph(&domain_id, &spec, "user")
        .map_err(cos::AppError::Other)?;
    note(
        "import",
        format!(
            "落库：节点 {} / 边 {} / 来源 {} / 节点↔来源 {} / 术语 {} / 术语前置 {} / 路径记录 {}",
            done.node_count,
            done.edge_count,
            done.source_count,
            done.link_count,
            done.term_count,
            done.prereq_count,
            done.path_entry_count
        ),
    );

    emit_report(&db, &domain_id)
}

/// 读图谱 JSON（形状 = build 阶段的 ```json 块）。
fn load(path: &str) -> Result<GraphSpec, cos::AppError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| cos::AppError::Other(format!("读图谱文件 {path} 失败: {e}")))?;
    serde_json::from_str(&text)
        .map_err(|e| cos::AppError::Other(format!("解析图谱 JSON {path} 失败: {e}")))
}

/// 输出一条 note 事件。
fn note(stage: &'static str, message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage,
        message: message.into(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 相对 crate 根（cargo test 的 cwd）。
    const GOLDEN: &str = "../../fixtures/golden/python.graph.json";

    /// 手写基准必须过工具层校验——它是契约的事实源，改坏了要当场发现。
    #[test]
    fn golden_python_passes_validation() {
        let spec = load(GOLDEN).unwrap();
        assert_eq!(validate(&spec), Vec::<String>::new());
        assert_eq!(spec.nodes.len(), 34);
        assert_eq!(spec.edges.len(), 8);
    }

    /// 过校验的基准落到临时库：34 节点 / 8 依赖边 / 1 根 5 分支。
    #[test]
    fn golden_python_lands_as_one_root_five_branches() {
        let dir = std::env::temp_dir().join(format!("ariadne-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");

        let spec = load(GOLDEN).unwrap();
        {
            let db = StateDb::open(&path).unwrap();
            let domain = db
                .ensure_domain("Python", &Calibration::placeholder().to_json())
                .unwrap();
            let done = db.insert_graph(&domain, &spec, "user").unwrap();
            assert_eq!((done.node_count, done.edge_count), (34, 8));

            let snap = db.snapshot(&domain).unwrap();
            assert_eq!(snap.overview.node, 34);
            assert_eq!(snap.overview.edge, 8);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
