//! 老库补列迁移：`CREATE TABLE IF NOT EXISTS` 不会给已存在的表加列，
//! `ADDED_COLUMNS` 是唯一补列通道；这里逐个验证「删列 → 重开 → 能读能写」。

use crate::db::{StateDb, UserSource};

/// 老库（还没有 `term.definition` 列）打开时自动补列。
///
/// 回归点：`CREATE TABLE IF NOT EXISTS` 对已存在的表什么都不做，不补列的话
/// 老库一 `SELECT definition` 就炸——而 `runs/` 与用户数据目录里都是老库。
#[test]
fn opening_an_old_db_adds_the_definition_column() {
    let dir = std::env::temp_dir().join(format!("ariadne-migrate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python").unwrap();
        // 把新列摘掉，模拟「加列之前」的库
        super::state::conn(&db)
            .execute("ALTER TABLE term DROP COLUMN definition", [])
            .unwrap();
    }
    // 重开即补列
    let db = StateDb::open(&path).unwrap();
    let dom = db.find_domain_id("Python").unwrap().unwrap();
    db.upsert_term(&dom, "装饰器", "没见过", Some("定义期执行"))
        .unwrap();
    let terms = db.list_terms(&dom).unwrap();
    assert_eq!(terms[0].definition.as_deref(), Some("定义期执行"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 老库（还没有 `domain.title` 列）打开时自动补列；补列后显示名回落需求。
#[test]
fn opening_an_old_db_adds_the_domain_title_column() {
    let dir = std::env::temp_dir().join(format!("ariadne-migrate-title-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python").unwrap();
        super::state::conn(&db)
            .execute("ALTER TABLE domain DROP COLUMN title", [])
            .unwrap();
    }
    let db = StateDb::open(&path).unwrap();
    let dom = db.find_domain_id("Python").unwrap().unwrap();
    assert!(!db.domain_has_title(&dom).unwrap());
    assert_eq!(db.domain_name(&dom).unwrap().as_deref(), Some("Python"));
    db.set_domain_title(&dom, "Python 入门").unwrap();
    assert_eq!(
        db.domain_name(&dom).unwrap().as_deref(),
        Some("Python 入门")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 老库（还没有 `domain.course_dir` 列）打开时自动补列。
#[test]
fn opening_an_old_db_adds_the_course_dir_column() {
    let dir = std::env::temp_dir().join(format!("ariadne-migrate-course-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("xv6").unwrap();
        super::state::conn(&db)
            .execute("ALTER TABLE domain DROP COLUMN course_dir", [])
            .unwrap();
    }
    let db = StateDb::open(&path).unwrap();
    let dom = db.find_domain_id("xv6").unwrap().unwrap();
    assert_eq!(db.domain_course_dir(&dom).unwrap(), None);
    db.set_domain_course_dir(&dom, Some("/tmp/xv6")).unwrap();
    assert_eq!(
        db.domain_course_dir(&dom).unwrap().as_deref(),
        Some("/tmp/xv6")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 老库（还没有 `edge.note` 列）打开时自动补列；补列后边解释能写能读。
#[test]
fn opening_an_old_db_adds_the_edge_note_column() {
    let dir =
        std::env::temp_dir().join(format!("ariadne-migrate-edge-note-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python").unwrap();
        super::state::conn(&db)
            .execute("ALTER TABLE edge DROP COLUMN note", [])
            .unwrap();
    }
    let db = StateDb::open(&path).unwrap();
    let dom = db.find_domain_id("Python").unwrap().unwrap();
    let spec: crate::graph::GraphSpec = serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"甲","parent":"R","depth":2,"evidence":"属推断待验"}],
           "edges":[{"pre":"R","suc":"A","note":"先学根"}]}"#,
    )
    .unwrap();
    db.insert_graph(&dom, &spec, "gen").unwrap();
    let edges = db.list_edges(&dom).unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].note.as_deref(), Some("先学根"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 老库（还没有 `source.path` 列）打开时自动补列。
#[test]
fn opening_an_old_db_adds_the_source_path_column() {
    let dir = std::env::temp_dir().join(format!(
        "ariadne-migrate-source-path-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.db");
    {
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("xv6").unwrap();
        super::state::conn(&db)
            .execute("ALTER TABLE source DROP COLUMN path", [])
            .unwrap();
    }
    let db = StateDb::open(&path).unwrap();
    let dom = db.find_domain_id("xv6").unwrap().unwrap();
    db.persist_user_sources(
        &dom,
        &[UserSource {
            title: "xv6 book".into(),
            url: None,
            path: Some("references/01-xv6-book.md".into()),
            content_hash: "abc123".into(),
            snippet: "第 1 章".into(),
        }],
    )
    .unwrap();
    let sources = db.list_sources(&dom).unwrap();
    assert_eq!(
        sources[0].path.as_deref(),
        Some("references/01-xv6-book.md")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
