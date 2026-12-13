//! 普通布局：主干/支线选位、列复用、生成中占位、统计。

use super::fixtures::*;
use super::*;

#[test]
fn trunk_turns_stack_down_column_zero() {
    let tree = branch("trunk", "", vec![turn("t1"), turn("t2")]);
    let layout = layout_of(&tree);
    assert_eq!(
        layout.turns,
        vec![
            Placed {
                id: "t1".into(),
                col: 0,
                row: 1
            },
            Placed {
                id: "t2".into(),
                col: 0,
                row: 2
            },
        ]
    );
    assert!(layout.summaries.is_empty());
    assert_eq!(
        layout.links,
        vec![Link {
            from: "t1".into(),
            to: "t2".into(),
            kind: LinkKind::Chain
        }]
    );
    assert_eq!(layout.ghost, None);
    assert_eq!((layout.total_turns, layout.total_branches), (2, 0));
}

/// 支线的轮从分叉行的下一行起，分叉轮横着连到第一张轮卡。
#[test]
fn branch_turns_start_below_the_fork_row() {
    let t1 = with_children(turn("t1"), vec![branch("br_1", "装饰器", vec![turn("t3")])]);
    let tree = branch("trunk", "", vec![t1]);
    let layout = layout_of(&tree);
    assert_eq!(placed(&layout, "t1").col, 0);
    assert_eq!(placed(&layout, "t1").row, 1);
    assert_eq!(placed(&layout, "t3").col, 1);
    assert_eq!(placed(&layout, "t3").row, 2);
    assert_eq!(
        layout.links,
        vec![Link {
            from: "t1".into(),
            to: "t3".into(),
            kind: LinkKind::Fork
        }]
    );
    assert_eq!((layout.total_turns, layout.total_branches), (2, 1));
}

/// 支线里多轮：第一轮接分叉连线，其后相邻轮竖着连成一条。
#[test]
fn branch_turns_chain_after_the_fork() {
    let t1 = with_children(
        turn("t1"),
        vec![branch("br_1", "装饰器", vec![turn("t2"), turn("t3")])],
    );
    let tree = branch("trunk", "", vec![t1]);
    let layout = layout_of(&tree);
    assert_eq!(
        layout.links,
        vec![
            Link {
                from: "t1".into(),
                to: "t2".into(),
                kind: LinkKind::Fork
            },
            Link {
                from: "t2".into(),
                to: "t3".into(),
                kind: LinkKind::Chain
            },
        ]
    );
}

/// 主干节点上的两条支线左右交替。
#[test]
fn trunk_branches_alternate_sides() {
    let tree = branch(
        "trunk",
        "",
        vec![
            turn("t1"),
            branch("br_1", "一", vec![turn("t2")]),
            branch("br_2", "二", vec![turn("t3")]),
        ],
    );
    let layout = layout_of(&tree);
    assert_eq!(placed(&layout, "t2").col, 1);
    assert_eq!(placed(&layout, "t3").col, -1);
}

/// 从**不同轮**岔出的支线也左右交替——旧实现按「父轮的第几个孩子」计数，
/// 每条都是各自的第 0 个，于是全挤到右边。
#[test]
fn branches_from_different_trunk_turns_take_both_sides() {
    let t1 = with_children(turn("t1"), vec![branch("br_1", "一", vec![turn("t2")])]);
    let t3 = with_children(turn("t3"), vec![branch("br_2", "二", vec![turn("t4")])]);
    let tree = branch("trunk", "", vec![t1, turn("t2"), t3]);
    let layout = layout_of(&tree);
    assert_eq!(placed(&layout, "t2").col, 1);
    assert_eq!(placed(&layout, "t4").col, -1);
}

/// 空支线不占列：后面那条有轮的支线仍拿首选那一侧。
#[test]
fn empty_branch_occupies_no_column() {
    let tree = branch(
        "trunk",
        "",
        vec![
            turn("t1"),
            branch("br_empty", "空", vec![]),
            branch("br_2", "有轮", vec![turn("t2")]),
        ],
    );
    let layout = layout_of(&tree);
    assert!(layout.summaries.is_empty());
    assert_eq!(placed(&layout, "t2").col, 1);
}

/// 一条支线只占自己那几行：它结束后，同一列下方的空位给后面的支线复用，
/// 不再因为「这一列被人用过」就永远往外推。
#[test]
fn lane_columns_are_reused_after_the_lane_ends() {
    let t1 = with_children(turn("t1"), vec![branch("br_1", "一", vec![turn("b1#t1")])]);
    let t2 = with_children(turn("t2"), vec![branch("br_2", "二", vec![turn("b2#t1")])]);
    let t4 = with_children(turn("t4"), vec![branch("br_3", "三", vec![turn("b3#t1")])]);
    let tree = branch("trunk", "", vec![t1, t2, turn("t3"), t4]);
    let layout = layout_of(&tree);

    assert_eq!(placed(&layout, "b1#t1").col, 1);
    assert_eq!(placed(&layout, "b2#t1").col, -1);
    assert_eq!(placed(&layout, "b3#t1").col, 1, "第三条回到第 1 列的空位");
    assert_eq!(
        placed(&layout, "b3#t1").row,
        5,
        "接在第 4 轮下面，不被旧占用推远"
    );
}

/// 支线的支线贴着父链：往靠主干的一侧能放就放，不跳过中间空隙。
#[test]
fn nested_branch_hugs_the_parent_lane() {
    let inner = with_children(
        turn("b1#t1"),
        vec![branch("br_2", "二", vec![turn("b2#t1")])],
    );
    let t1 = with_children(turn("t1"), vec![branch("br_1", "一", vec![inner])]);
    let tree = branch("trunk", "", vec![t1]);
    let layout = layout_of(&tree);

    assert_eq!(placed(&layout, "b2#t1").col, 2);
    assert_eq!(placed(&layout, "b2#t1").row, 3);
}

/// 生成中的那一轮提前占位：兄弟支线让开；轮落库后位置一模一样，不二次跳格。
#[test]
fn pending_ghost_reserves_its_slot_and_landing_matches() {
    let t1 = with_children(
        turn("t1"),
        vec![
            branch("br_1", "一", vec![]),
            branch("br_a", "甲", vec![turn("ba#t1")]),
            branch("br_c", "丙", vec![turn("bc#t1")]),
        ],
    );
    let tree = branch("trunk", "", vec![t1.clone()]);

    let pending = conversation_layout(
        &tree,
        LayoutOptions {
            pending: Some(Pending::Branch("br_1")),
            ..Default::default()
        },
    );
    assert_eq!(pending.ghost, Some(Ghost { col: 1, row: 2 }));
    assert_eq!(
        (placed(&pending, "bc#t1").col, placed(&pending, "bc#t1").row),
        (1, 3),
        "让开占位那一格"
    );

    let landed_tree = {
        let mut landed = t1.clone();
        for child in &mut landed.children {
            if child.id == "br_1" {
                child.children.push(turn("b1#t1"));
            }
        }
        branch("trunk", "", vec![landed])
    };
    let landed = layout_of(&landed_tree);
    assert_eq!(landed.ghost, None);
    let landed_turn = placed(&landed, "b1#t1");
    assert_eq!(landed_turn.col, pending.ghost.unwrap().col);
    assert_eq!(landed_turn.row, pending.ghost.unwrap().row);
    for placed_turn in &pending.turns {
        assert_eq!(
            landed.turns.iter().find(|item| item.id == placed_turn.id),
            Some(placed_turn),
            "已有卡片不因占位卡落库而挪位"
        );
    }
    assert!(pending.summaries.is_empty());
}

/// 没有生成中的轮时不预留任何格子。
#[test]
fn no_pending_means_no_ghost() {
    let tree = branch("trunk", "", vec![turn("t1")]);
    assert_eq!(layout_of(&tree).ghost, None);
}
