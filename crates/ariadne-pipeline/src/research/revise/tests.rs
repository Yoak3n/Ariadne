//! 课程修订的回归测试：应用 / 干跑 / 上限 / 回滚 / 重开。

use std::path::{Path, PathBuf};

use ariadne_agent::domain::{CourseRevisionSubmission, MoveNode, NewEdge, NewNode, SpecRevision};
use cos::llm::{AssistantMessage, ContentBlock};
use cos::session::{Session, SessionEventData, TurnEndReason};
use cos::UserMessage;

use crate::chat::session::save_session;
use crate::db::StateDb;
use crate::graph::{GraphSpec, NodeSpec};

use super::{apply_revision, restart_course};

fn node(id: &str, label: &str, parent: Option<&str>, depth: u32) -> NodeSpec {
    NodeSpec {
        id: id.into(),
        label: label.into(),
        summary: None,
        parent: parent.map(str::to_string),
        depth: Some(depth),
        tier: String::new(),
        evidence: "属推断待验".into(),
        sources: Vec::new(),
    }
}

/// 根 + branches 个一级分支 + 其余叶子（总节点数 = node_count）。
fn base_spec(node_count: usize, branches: usize) -> GraphSpec {
    let mut nodes = vec![node("root", "根", None, 1)];
    for i in 0..branches {
        nodes.push(node(&format!("b{i}"), &format!("分支{i}"), Some("root"), 2));
    }
    let leaves = node_count.saturating_sub(1 + branches);
    for i in 0..leaves {
        nodes.push(node(
            &format!("l{i}"),
            &format!("叶{i}"),
            Some(&format!("b{}", i % branches)),
            3,
        ));
    }
    GraphSpec {
        nodes,
        edges: Vec::new(),
        terms: Vec::new(),
        path: vec!["b0".into()],
        sources: Vec::new(),
        path_entries: Vec::new(),
    }
}

fn fixture(node_count: usize, branches: usize) -> (StateDb, String) {
    let db = StateDb::open_in_memory().unwrap();
    let domain = db.ensure_domain("测试课").unwrap();
    db.insert_graph(&domain, &base_spec(node_count, branches), "gen")
        .unwrap();
    (db, domain)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ariadne-revise-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn intro() -> NewNode {
    NewNode {
        label: "导论".into(),
        parent: "分支0".into(),
        placement: "first".into(),
        reference: None,
        evidence: "属推断待验".into(),
        summary: Some("先讲发展历史".into()),
        sources: Vec::new(),
        reason: "用户要求先讲发展历史".into(),
    }
}

fn intro_spec() -> SpecRevision {
    SpecRevision {
        node: "导论".into(),
        objectives: vec!["能说出操作系统从批处理到分时的变化".into()],
        scope_in: vec!["批处理".into(), "分时".into()],
        scope_out: vec!["不展开调度算法".into()],
        terms: Vec::new(),
        evidence_ids: Vec::new(),
        length_budget: Some("600 字".into()),
        acceptance: vec!["能用自己的话讲清为什么需要操作系统".into()],
        reason: "导论只铺背景".into(),
    }
}

fn revision(nodes: Vec<NewNode>, specs: Vec<SpecRevision>) -> CourseRevisionSubmission {
    CourseRevisionSubmission {
        add_nodes: nodes,
        specs,
        ..CourseRevisionSubmission::default()
    }
}

fn row_id(db: &StateDb, domain: &str, label: &str) -> String {
    let nodes = db.list_nodes(domain).unwrap();
    nodes
        .into_iter()
        .find(|node| node.label == label)
        .unwrap_or_else(|| panic!("应有节点 {label}"))
        .id
}

#[test]
fn dry_run_does_not_write_and_apply_adds_node_and_spec() {
    let (db, domain) = fixture(20, 5);
    let backup = temp_dir("apply");
    let patch = revision(vec![intro()], vec![intro_spec()]);

    let (applied, report) = apply_revision(&db, &domain, &patch, &backup, true).unwrap();
    assert!(report.ok, "{report:?}");
    assert_eq!(report.node_count, 21);
    assert_eq!(report.branch_count, 5);
    assert_eq!(applied.added, 1);
    assert_eq!(db.list_nodes(&domain).unwrap().len(), 20, "干跑不写库");
    assert!(
        db.list_chapter_specs(&domain).unwrap().is_empty(),
        "干跑不写规格"
    );

    let (applied, report) = apply_revision(&db, &domain, &patch, &backup, false).unwrap();
    assert!(report.ok, "{report:?}");
    assert_eq!(applied.added, 1);
    assert_eq!(applied.specs, 1);
    assert_eq!(db.list_nodes(&domain).unwrap().len(), 21);
    assert!(db
        .list_chapter_specs(&domain)
        .unwrap()
        .iter()
        .any(|spec| spec.node_id == row_id(&db, &domain, "导论")));
    assert!(
        Path::new(applied.backup_path.as_deref().unwrap()).exists(),
        "应用前要落备份"
    );
}

#[test]
fn revision_edge_reason_is_persisted_as_note() {
    let (db, domain) = fixture(20, 5);
    let backup = temp_dir("edge-note");
    let pre = row_id(&db, &domain, "分支0");
    let suc = row_id(&db, &domain, "分支1");

    let mut patch = CourseRevisionSubmission::default();
    patch.add_edges.push(NewEdge {
        pre: "分支0".into(),
        suc: "分支1".into(),
        kind: "prereq".into(),
        reason: "先学分支0再进分支1".into(),
    });

    let (applied, report) = apply_revision(&db, &domain, &patch, &backup, false).unwrap();
    assert!(report.ok, "{report:?}");
    assert_eq!(applied.edges, 1);
    let edges = db.list_edges(&domain).unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].pre_id, pre);
    assert_eq!(edges[0].suc_id, suc);
    assert_eq!(edges[0].note.as_deref(), Some("先学分支0再进分支1"));
}

#[test]
fn move_node_changes_parent_and_can_be_applied() {
    let (db, domain) = fixture(20, 5);
    let backup = temp_dir("move");
    let before = db.list_nodes(&domain).unwrap();
    let leaf = before.iter().find(|node| node.label == "叶0").unwrap();
    let target = before.iter().find(|node| node.label == "分支1").unwrap();
    assert_eq!(
        leaf.parent_id.as_deref(),
        Some(
            before
                .iter()
                .find(|node| node.label == "分支0")
                .unwrap()
                .id
                .as_str()
        )
    );

    let mut patch = CourseRevisionSubmission::default();
    patch.move_nodes.push(MoveNode {
        node: "叶0".into(),
        parent: "分支1".into(),
        placement: "last".into(),
        reference: None,
        reason: "测试移动".into(),
    });

    let (applied, report) = apply_revision(&db, &domain, &patch, &backup, false).unwrap();
    assert!(report.ok, "{report:?}");
    assert_eq!(applied.moved, 1);
    let after = db.list_nodes(&domain).unwrap();
    let moved = after.iter().find(|node| node.label == "叶0").unwrap();
    assert_eq!(moved.parent_id.as_deref(), Some(target.id.as_str()));
}

#[test]
fn retire_leaf_stays_within_the_node_budget() {
    let (db, domain) = fixture(21, 5);
    let backup = temp_dir("retire");
    let mut patch = CourseRevisionSubmission::default();
    patch.retire_nodes.push(ariadne_agent::domain::RetireNode {
        node: "叶0".into(),
        reason: "测试撤下".into(),
    });

    let (applied, report) = apply_revision(&db, &domain, &patch, &backup, false).unwrap();
    assert!(report.ok, "{report:?}");
    assert_eq!(applied.retired, 1);
    assert_eq!(report.node_count, 20, "21 撤 1 = 20，仍在预算内");
    assert!(
        db.list_nodes(&domain)
            .unwrap()
            .iter()
            .all(|node| node.label != "叶0"),
        "撤下的节点不再出现在 live 列表"
    );
}

#[test]
fn ninth_branch_is_rejected_by_the_whole_graph_validator() {
    let (db, domain) = fixture(25, 8);
    let backup = temp_dir("branch9");
    let mut top = intro();
    top.parent = "根".into();
    top.placement = "last".into();
    let patch = revision(vec![top], Vec::new());

    let (_, report) = apply_revision(&db, &domain, &patch, &backup, true).unwrap();
    assert!(!report.ok, "第 9 个一级分支必须被拒：{report:?}");
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.contains("一级分支数 9")),
        "{:?}",
        report.violations
    );
    assert_eq!(db.list_nodes(&domain).unwrap().len(), 25, "拒收不落库");
}

#[test]
fn node_count_is_no_longer_capped() {
    let (db, domain) = fixture(40, 8);
    let backup = temp_dir("cap41");
    let mut extra = intro();
    extra.label = "多出来的一节".into();
    let patch = revision(vec![extra], Vec::new());

    // 40 → 41 不再被拒：节点数按内容需要，不设硬上限。
    let (_, report) = apply_revision(&db, &domain, &patch, &backup, false).unwrap();
    assert!(report.ok, "节点总数不设硬限：{report:?}");
    assert!(
        !report
            .violations
            .iter()
            .any(|violation| violation.contains("节点数")),
        "{:?}",
        report.violations
    );
    assert_eq!(db.list_nodes(&domain).unwrap().len(), 41);
}

#[test]
fn duplicate_label_rolls_back_on_real_apply() {
    let (db, domain) = fixture(20, 5);
    let backup = temp_dir("dup");
    let mut dup = intro();
    dup.label = "分支0".into();
    let patch = revision(vec![dup], Vec::new());

    let error = apply_revision(&db, &domain, &patch, &backup, false).unwrap_err();
    assert!(error.contains("未通过整图校验"), "{error}");
    assert_eq!(db.list_nodes(&domain).unwrap().len(), 20, "失败要回滚");
}

#[test]
fn apply_returns_start_node_without_moving_the_user() {
    let (db, domain) = fixture(20, 5);
    let backup = temp_dir("start");
    let before = db
        .snapshot(&domain)
        .unwrap()
        .current_node_id
        .expect("夹具应有起点");
    let mut patch = revision(vec![intro()], vec![intro_spec()]);
    patch.start_node = Some("导论".into());

    let (applied, report) = apply_revision(&db, &domain, &patch, &backup, false).unwrap();
    assert!(report.ok, "{report:?}");
    let start = applied.start_node_id.expect("应解析出起点");
    assert_eq!(
        db.snapshot(&domain).unwrap().current_node_id.as_deref(),
        Some(before.as_str()),
        "应用修订不偷偷挪用户位置"
    );

    let restarted = restart_course(&db, &domain, &temp_dir("start-chat"), Some(&start)).unwrap();
    assert_eq!(restarted.current_node_id.as_deref(), Some(start.as_str()));
}

#[test]
fn digest_carries_specs_and_the_last_lesson() {
    let (db, domain) = fixture(20, 5);
    let chat = temp_dir("digest-chat");
    let session = Session::new("chat-测试课");
    session.append(SessionEventData::TurnStart { turn: 1 });
    session.append(SessionEventData::UserMessage(UserMessage::new("开始本节")));
    session.append(SessionEventData::AssistantMessage {
        turn: 1,
        step: 1,
        message: AssistantMessage::new(vec![ContentBlock::Text {
            text: "打开 kernel/entry.S，整份文件只有十行有效代码".into(),
        }]),
        usage: None,
    });
    session.append(SessionEventData::TurnEnd {
        turn: 1,
        reason: TurnEndReason::Completed,
    });
    save_session(&session, &chat, "测试课").unwrap();

    let digest = super::digest::revision_digest(&db, &domain, &chat, "测试课").unwrap();
    assert!(digest.contains("分支0"), "{digest}");
    assert!(digest.contains("无规格"), "没有规格的节点要明说：{digest}");
    assert!(
        digest.contains("打开 kernel/entry.S"),
        "上一节正文要带进来：{digest}"
    );

    std::fs::write(chat.join("grill.md"), "\n## 用户\n预备太难，先讲发展历史\n").unwrap();
    let digest = super::digest::revision_digest(&db, &domain, &chat, "测试课").unwrap();
    assert!(
        digest.contains("最近对话") && digest.contains("预备太难"),
        "连续追问要能看到最近的对话：{digest}"
    );

    let task = super::task::revision_task("预备太难，先讲发展历史", &digest, 20, 5, false);
    let requirement_at = task.find("预备太难").expect("用户要求要在场");
    let digest_at = task.find("当前图谱（阅读序").expect("摘要要在场");
    assert!(requirement_at < digest_at, "用户要求要排在摘要前面");
    assert!(task.contains("5–8"), "一级分支上限仍在");
    assert!(!task.contains("20–40"), "节点总数不再有 20–40 上限");
    assert!(task.contains("深度 ≤5"), "修订深度跟图谱上限同口径：{task}");
}

#[test]
fn restart_archives_session_and_resets_learning_state() {
    let (db, domain) = fixture(20, 5);
    let chat = temp_dir("restart-chat");
    std::fs::write(chat.join("session.jsonl"), "{}").unwrap();
    db.set_node_lifecycle(&row_id(&db, &domain, "叶0"), "已巩固")
        .unwrap();

    let report = restart_course(&db, &domain, &chat, Some("分支0")).unwrap();
    assert!(report.archived_session.is_some());
    assert!(!chat.join("session.jsonl").exists(), "旧会话要归档");
    assert_eq!(report.nodes_reset, 20);
    assert!(
        db.list_nodes(&domain)
            .unwrap()
            .iter()
            .all(|node| node.lifecycle == "待补"),
        "重开课程要把学习状态清回待补"
    );
    assert_eq!(
        db.snapshot(&domain).unwrap().current_node_id.as_deref(),
        Some(row_id(&db, &domain, "分支0").as_str())
    );
}

/// 补齐轮抓过的新来源：新节点 sources 可以写 URL，编排层按抓取台账落库后解析。
#[test]
fn new_node_can_cite_a_just_fetched_url() {
    let (db, domain) = fixture(9, 5);
    let url = "https://example.com/just-fetched";
    db.persist_fetched_sources(
        &domain,
        &[ariadne_agent::domain::FetchRecord {
            requested: url.to_string(),
            url: url.to_string(),
            title: "Just fetched".to_string(),
            content_hash: "hash-url".to_string(),
            snippet: "正文开头".to_string(),
            chars: 42,
            truncated: false,
        }],
        "2026-11-15T00:00:00Z",
    )
    .unwrap();
    let source_id = db
        .list_sources(&domain)
        .unwrap()
        .into_iter()
        .find(|source| source.url.as_deref() == Some(url))
        .unwrap()
        .id;

    let mut submission = CourseRevisionSubmission::default();
    submission.add_nodes.push(NewNode {
        label: "新页".into(),
        parent: "分支0".into(),
        placement: "last".into(),
        reference: None,
        evidence: "锚定依据".into(),
        summary: None,
        sources: vec![ariadne_agent::domain::SourceRefSubmission::Id(
            url.to_string(),
        )],
        reason: "刚抓过的来源".into(),
    });
    let (applied, report) =
        apply_revision(&db, &domain, &submission, &temp_dir("url-source"), false).unwrap();
    assert!(report.ok, "按 URL 解析来源应能通过：{report:?}");
    assert_eq!(applied.added, 1);
    let node = db
        .list_nodes(&domain)
        .unwrap()
        .into_iter()
        .find(|node| node.label == "新页")
        .expect("新节点应落库");
    let materials = db.materials_of_node(&node.id).unwrap();
    assert_eq!(materials.len(), 1);
    assert_eq!(materials[0].source_id, source_id);
}
