//! 折叠支线：默认只有一张摘要卡，点开后轮卡展开在下面；收起时子树一起收。

use std::collections::HashSet;

use super::fixtures::*;
use super::*;

/// 折叠支线只画一张摘要卡，轮卡收起来；统计仍按整棵树算。
#[test]
fn folded_branch_shows_only_its_summary_card() {
    let b = closed_branch("br_1", "这一支的结论", vec![turn("b1#t1"), turn("b1#t2")]);
    let tree = branch("trunk", "", vec![with_children(turn("t1"), vec![b])]);
    let layout = layout_of(&tree);

    assert_eq!(layout.turns.len(), 1, "只看得见主干轮");
    assert_eq!(layout.summaries.len(), 1);
    let summary = &layout.summaries[0];
    assert_eq!(summary.branch, "br_1");
    assert_eq!((summary.col, summary.row), (1, 2));
    assert!(!summary.expanded);
    assert_eq!(summary.turns, 2, "收起时按钮要报出藏了几轮");
    assert_eq!(summary.anchor.as_deref(), Some("t1"));
    assert_eq!(summary.text, "这一支的结论");
    assert_eq!((layout.total_turns, layout.total_branches), (3, 1));
}

/// 点开摘要卡：轮卡在摘要下面展开，摘要卡不移位。
#[test]
fn expanding_a_folded_branch_reveals_its_turns_below_the_summary() {
    let b = closed_branch("br_1", "结论", vec![turn("b1#t1"), turn("b1#t2")]);
    let tree = branch("trunk", "", vec![with_children(turn("t1"), vec![b])]);
    let layout = conversation_layout(
        &tree,
        LayoutOptions {
            expanded: HashSet::from(["br_1".to_string()]),
            ..Default::default()
        },
    );

    assert_eq!(layout.summaries.len(), 1);
    let summary = &layout.summaries[0];
    assert!(summary.expanded);
    assert_eq!((summary.col, summary.row), (1, 2));
    assert_eq!(
        (placed(&layout, "b1#t1").col, placed(&layout, "b1#t1").row),
        (1, 3)
    );
    assert_eq!(
        (placed(&layout, "b1#t2").col, placed(&layout, "b1#t2").row),
        (1, 4)
    );
    assert_eq!(
        layout.links,
        vec![Link {
            from: "b1#t1".into(),
            to: "b1#t2".into(),
            kind: LinkKind::Chain
        }],
        "第一轮由摘要卡的链线接过来，布局只记轮与轮之间的链"
    );
}

/// 收起时子支线也一起收起，不留下悬空的卡片。
#[test]
fn folded_branch_hides_its_nested_branches() {
    let inner = with_children(
        turn("b1#t1"),
        vec![branch("br_2", "二", vec![turn("b2#t1")])],
    );
    let b = closed_branch("br_1", "结论", vec![inner]);
    let tree = branch("trunk", "", vec![with_children(turn("t1"), vec![b])]);
    let layout = layout_of(&tree);

    assert_eq!(layout.summaries.len(), 1);
    assert_eq!(layout.summaries[0].branch, "br_1");
    assert!(layout
        .turns
        .iter()
        .all(|placed| !placed.id.starts_with("br_")));
    assert_eq!(layout.total_branches, 2, "统计仍算上子支线");
}
