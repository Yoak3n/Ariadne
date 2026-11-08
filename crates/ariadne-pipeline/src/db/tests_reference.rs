//! 用户参考资料落 source 表：幂等、可核验指纹、构建时复用同一行。

use crate::db::{StateDb, UserSource};
use crate::graph::GraphSpec;

fn user_source(title: &str, url: Option<&str>, hash: &str) -> UserSource {
    UserSource {
        title: title.to_string(),
        url: url.map(str::to_string),
        path: None,
        content_hash: hash.to_string(),
        snippet: format!("{title} 的开头"),
    }
}

#[test]
fn user_sources_are_idempotent_and_hash_readable() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    let written = db
        .persist_user_sources(&dom, &[user_source("讲义.pdf", None, "abc123")])
        .unwrap();
    assert_eq!(written, 1);
    assert_eq!(
        db.persist_user_sources(&dom, &[user_source("讲义.pdf", None, "abc123")])
            .unwrap(),
        0,
        "同指纹重复落库应跳过"
    );

    let sources = db.list_sources(&dom).unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].imported_by, "user");
    assert_eq!(sources[0].grade, "锚定");
    assert!(sources[0].fetched_at.is_some());
    assert_eq!(sources[0].content_hash.as_deref(), Some("abc123"));
    assert_eq!(sources[0].url, None);
    assert!(db.user_source_hashes(&dom).unwrap().contains("abc123"));
}

/// 构建阶段的来源条目按指纹复用种子行，不重复出行。
#[test]
fn graph_source_reuses_user_reference_row() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.persist_user_sources(&dom, &[user_source("讲义.pdf", None, "abc123")])
        .unwrap();

    let spec: GraphSpec = serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"语言基础","parent":"R","depth":2,"evidence":"锚定依据","sources":["S1"]}],
           "edges":[],
           "sources":[{"id":"S1","title":"讲义","grade":"锚定","fingerprint":"abc123"}]}"#,
    )
    .unwrap();
    let inserted = db.insert_graph(&dom, &spec, "gen").unwrap();
    assert_eq!(inserted.source_count, 1);
    assert_eq!(inserted.fetched_source_count, 1, "用户资料算可核验来源");

    let sources = db.list_sources(&dom).unwrap();
    assert_eq!(sources.len(), 1, "同一份材料不应重复出行");
    assert_eq!(sources[0].imported_by, "user");
    assert_eq!(sources[0].title, "讲义.pdf");
    assert_eq!(sources[0].content_hash.as_deref(), Some("abc123"));
}

/// 用户提供的网页按 URL 复用（摄取时已抓过，构建时不用再 fetch）。
#[test]
fn graph_source_reuses_user_url_row() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("Python").unwrap();
    db.persist_user_sources(
        &dom,
        &[user_source(
            "官方教程",
            Some("https://docs.example/guide"),
            "webhash",
        )],
    )
    .unwrap();

    let spec: GraphSpec = serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"语言基础","parent":"R","depth":2,"evidence":"锚定依据","sources":["S1"]}],
           "edges":[],
           "sources":[{"id":"S1","title":"官方教程","url":"https://docs.example/guide",
                       "grade":"锚定","fingerprint":"whatever"}]}"#,
    )
    .unwrap();
    db.insert_graph(&dom, &spec, "gen").unwrap();

    let sources = db.list_sources(&dom).unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].imported_by, "user");
    assert_eq!(
        sources[0].url.as_deref(),
        Some("https://docs.example/guide")
    );
    assert!(db
        .fetched_source_urls(&dom)
        .unwrap()
        .contains("https://docs.example/guide"));
}

/// 材料锚点：来源正文路径 + `node_source.locator` 一起读得出来。
#[test]
fn materials_of_node_carry_path_and_locator() {
    let db = StateDb::open_in_memory().unwrap();
    let dom = db.ensure_domain("xv6").unwrap();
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

    let spec: GraphSpec = serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"进程","parent":"R","depth":2,"evidence":"锚定依据",
              "sources":[{"id":"S1","locator":"第 3 章"}]}],
           "edges":[],
           "sources":[{"id":"S1","title":"xv6 book","grade":"锚定","fingerprint":"abc123"}]}"#,
    )
    .unwrap();
    db.insert_graph(&dom, &spec, "gen").unwrap();

    let node_id = db
        .list_nodes(&dom)
        .unwrap()
        .into_iter()
        .find(|n| n.label == "进程")
        .expect("节点应已落库")
        .id;
    let materials = db.materials_of_node(&node_id).unwrap();
    assert_eq!(materials.len(), 1);
    assert_eq!(materials[0].title, "xv6 book");
    assert_eq!(materials[0].locator.as_deref(), Some("第 3 章"));
    assert_eq!(
        materials[0].path.as_deref(),
        Some("references/01-xv6-book.md")
    );
    assert_eq!(materials[0].content_hash.as_deref(), Some("abc123"));
}
