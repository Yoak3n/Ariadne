//! 用户框架种子：前序落库、标题、created_by、无规格。

use ariadne_agent::domain::{DraftNode, FrameworkDraft};

use super::StateDb;

fn draft() -> FrameworkDraft {
    FrameworkDraft {
        title: "异步编程".into(),
        root: DraftNode {
            label: "异步编程".into(),
            children: vec![
                DraftNode {
                    label: "事件循环".into(),
                    children: vec![],
                },
                DraftNode {
                    label: "协程".into(),
                    children: vec![DraftNode {
                        label: "async/await".into(),
                        children: vec![],
                    }],
                },
            ],
        },
        notes: String::new(),
    }
}

#[test]
fn seed_writes_a_user_tree_in_preorder() {
    let db = StateDb::open_in_memory().unwrap();
    let report = db
        .seed_framework("我想学异步编程", "异步编程", &draft())
        .unwrap();
    assert_eq!(report.node_count, 4);
    assert_eq!(report.branch_count, 2);
    assert_eq!(report.depth_max, 3);
    assert_eq!(
        db.domain_name(&report.domain_id).unwrap().as_deref(),
        Some("异步编程")
    );
    let nodes = db.list_nodes(&report.domain_id).unwrap();
    let labels: Vec<&str> = nodes.iter().map(|node| node.label.as_str()).collect();
    assert_eq!(labels, ["异步编程", "事件循环", "协程", "async/await"]);
    assert!(db.has_user_nodes(&report.domain_id).unwrap());
    assert!(db.list_chapter_specs(&report.domain_id).unwrap().is_empty());
}

#[test]
fn seed_rejects_duplicate_labels_before_writing() {
    let db = StateDb::open_in_memory().unwrap();
    let mut bad = draft();
    bad.root.children.push(DraftNode {
        label: "事件循环".into(),
        children: vec![],
    });
    assert!(db
        .seed_framework("我想学异步编程", "异步编程", &bad)
        .is_err());
}
