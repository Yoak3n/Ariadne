//! 课程级硬删除：库行 + 应用私有文件（ADR-0017）。
//!
//! 打开库、取领域行、算课程文件，先在一个事务里删库，再删文件。
//! 文件清理是 best-effort：库行已提交后，个别文件删不掉只记日志，不回滚。
//! **同名课程还有别的行时不删文件**——文件按需求名的 slug 共用，删了会伤到另一门。

use std::path::{Path, PathBuf};

use ariadne_pipeline::db::DomainDelete;

use crate::config::paths;

/// 删除一门课程；`domain_id` 精确到行，绝不用 name / latest 兜底。
pub fn delete_course(db_path: &Path, domain_id: &str) -> Result<(), String> {
    if !db_path.exists() {
        return Err(format!("状态库不存在：{}", db_path.display()));
    }
    let db = super::learning_state::open(db_path)?;
    let row = db
        .domain_row(domain_id)?
        .ok_or_else(|| format!("库里没有课程行 {domain_id}"))?;
    let course_dir = row
        .course_dir
        .as_deref()
        .filter(|dir| !dir.trim().is_empty())
        .map(Path::new);
    let artifacts = paths::course_artifacts(db_path, &row.name, course_dir);

    let report = db.delete_domain(domain_id)?;
    log::info!(
        "[delete] 删除课程「{}」({})：{}",
        row.title,
        row.id,
        summary(&report)
    );

    // 查同名行失败时保守保留文件：库行已经删了，宁可留几个文件也不要误伤另一门课。
    let has_sibling = match db.find_domain_id(&row.name) {
        Ok(sibling) => sibling.is_some(),
        Err(error) => {
            log::warn!(
                "[delete] 查同名课程失败（{}），保守起见保留文件: {error}",
                row.name
            );
            true
        }
    };
    if has_sibling {
        log::warn!(
            "[delete] 需求「{}」还有同名课程，保留课程文件（{} 个候选路径）",
            row.name,
            artifacts.len()
        );
        return Ok(());
    }

    remove_artifacts(&artifacts);
    Ok(())
}

fn summary(report: &DomainDelete) -> String {
    format!(
        "节点 {} / 边 {} / 来源 {} / 术语 {} / 卡片 {} / 规格 {} / 计划 {} / 步骤 {}",
        report.nodes,
        report.edges,
        report.sources,
        report.terms,
        report.cards,
        report.chapter_specs,
        report.plans,
        report.steps
    )
}

/// 逐个删；`NotFound` 是正常情况（候选路径本来就可能不存在）。
fn remove_artifacts(artifacts: &[PathBuf]) {
    for path in artifacts {
        let result = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        match result {
            Ok(()) => log::info!("[delete] 已删除 {}", path.display()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => log::warn!("[delete] 删除 {} 失败: {error}", path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_pipeline::db::StateDb;
    use ariadne_pipeline::run::slugify_domain;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ariadne-delete-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch_file(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, b"x").unwrap();
    }

    fn seed(root: &Path, name: &str) -> (PathBuf, String) {
        let db_path = root.join("state.db");
        let db = StateDb::open(&db_path).unwrap();
        let id = db.ensure_domain(name).unwrap();
        (db_path, id)
    }

    /// 造齐所有课程私有文件 + 不该被删的诱饵。
    fn artifacts(root: &Path, name: &str, course: &Path) -> Vec<PathBuf> {
        let slug = slugify_domain(name);
        let mut files = vec![
            root.join(format!("chat-{slug}/session.jsonl")),
            root.join(format!("chat-{name}/session.jsonl")),
            root.join(format!("research-{slug}/sources/a.md")),
            root.join(format!("sessions/{slug}/build.jsonl")),
            root.join(format!("check-{slug}.jsonl")),
            root.join(format!("session-{slug}.jsonl")),
            course.join(format!(".ariadne/research-{slug}/sources/b.md")),
        ];
        for file in &files {
            touch_file(file);
        }
        // 诱饵：不能删。
        touch_file(&root.join("logs/app.log"));
        touch_file(&root.join("other-course/keep.txt"));
        touch_file(&course.join("main.c"));
        touch_file(&course.join(".ariadne/shell/call.log"));
        files.push(root.join("logs/app.log"));
        files.push(root.join("other-course/keep.txt"));
        files.push(course.join("main.c"));
        files.push(course.join(".ariadne/shell/call.log"));
        files
    }

    #[test]
    fn delete_removes_db_row_and_course_artifacts_but_keeps_decoys() {
        let root = temp_dir("files");
        let course = root.join("course");
        let name = "Python 异步";
        let (db_path, id) = seed(&root, name);
        {
            let db = StateDb::open(&db_path).unwrap();
            db.set_domain_course_dir(&id, Some(course.to_str().unwrap()))
                .unwrap();
        }
        let files = artifacts(&root, name, &course);

        delete_course(&db_path, &id).unwrap();

        let db = StateDb::open(&db_path).unwrap();
        assert!(db.domain_row(&id).unwrap().is_none(), "库行应已删除");
        for file in &files[..7] {
            assert!(!file.exists(), "课程文件应删除：{}", file.display());
        }
        for decoy in &files[7..] {
            assert!(decoy.exists(), "诱饵不应被删：{}", decoy.display());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn same_name_sibling_keeps_the_shared_files() {
        let root = temp_dir("same-name");
        let name = "同名课";
        let (db_path, first) = seed(&root, name);
        let (_, second) = seed(&root, name);
        let shared = root.join(format!("chat-{}/session.jsonl", slugify_domain(name)));
        touch_file(&shared);

        delete_course(&db_path, &first).unwrap();

        let db = StateDb::open(&db_path).unwrap();
        assert!(db.domain_row(&first).unwrap().is_none());
        assert!(db.domain_row(&second).unwrap().is_some(), "另一行应保留");
        assert!(shared.exists(), "同名课程共用文件，不能删");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unknown_domain_errors_without_touching_files() {
        let root = temp_dir("missing");
        let (db_path, _) = seed(&root, "Python");
        let file = root.join("chat-Python/session.jsonl");
        touch_file(&file);

        assert!(delete_course(&db_path, "dom_不存在").is_err());
        assert!(file.exists(), "找不到行时不能动文件");
        let _ = std::fs::remove_dir_all(&root);
    }
}
