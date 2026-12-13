use super::links::{drawn_links, ghost_link, summary_links, DrawnLink};
use super::*;
use crate::features::conversation::layout::{Link, LinkKind, Placed, SummaryCard};

/// 链线在卡片中缝、分叉线从侧缘中间出发、落到目标卡顶。
#[test]
fn links_anchor_to_card_edges() {
    let layout = Layout {
        turns: vec![
            Placed {
                id: "t1".into(),
                col: 0,
                row: 1,
            },
            Placed {
                id: "t2".into(),
                col: 0,
                row: 2,
            },
            Placed {
                id: "t3".into(),
                col: 1,
                row: 2,
            },
        ],
        links: vec![
            Link {
                from: "t1".into(),
                to: "t2".into(),
                kind: LinkKind::Chain,
            },
            Link {
                from: "t1".into(),
                to: "t3".into(),
                kind: LinkKind::Fork,
            },
        ],
        ghost: None,
        ..Layout::default()
    };
    let col_step = CARD_W + layout::COL_GAP;
    let row_step = CARD_H + layout::ROW_GAP;
    let drawn = drawn_links(&layout, 0, col_step, row_step);
    assert_eq!(
        drawn,
        vec![
            DrawnLink::Chain {
                x: PAD + CARD_W / 2.0,
                y0: PAD + row_step + CARD_H,
                y1: PAD + row_step * 2.0,
            },
            DrawnLink::Fork {
                sx: PAD + CARD_W,
                sy: PAD + row_step + CARD_H / 2.0,
                tx: PAD + col_step + CARD_W / 2.0,
                ty: PAD + row_step * 2.0,
            },
        ]
    );
}

/// 适配包围盒只覆盖真正有卡的行列：首行从第 1 行起，负列整段补到左留白之后。
#[test]
fn content_box_covers_the_card_grid() {
    let layout = Layout {
        turns: vec![
            Placed {
                id: "t1".into(),
                col: -1,
                row: 1,
            },
            Placed {
                id: "t2".into(),
                col: 2,
                row: 3,
            },
        ],
        links: Vec::new(),
        ghost: None,
        ..Layout::default()
    };
    let (x, y, w, h) = content_box(&layout, None).unwrap();
    assert_eq!(x, PAD);
    assert_eq!(y, PAD + CARD_H + layout::ROW_GAP);
    assert_eq!(w, 3.0 * (CARD_W + layout::COL_GAP) + CARD_W);
    assert_eq!(h, 2.0 * (CARD_H + layout::ROW_GAP) + CARD_H);
    assert_eq!(content_box(&Layout::default(), None), None);
}

/// 生成中的占位卡也要进包围盒：否则适配会把它挤出可视区。
#[test]
fn content_box_includes_the_generating_card() {
    let layout = Layout {
        turns: vec![Placed {
            id: "t1".into(),
            col: 0,
            row: 1,
        }],
        links: Vec::new(),
        ghost: None,
        ..Layout::default()
    };
    let spot = PendingSpot {
        col: 0,
        row: 2,
        anchor: None,
    };
    let (_, _, _, h) = content_box(&layout, Some(&spot)).unwrap();
    assert_eq!(h, CARD_H + layout::ROW_GAP + CARD_H, "占位卡那一行要算进来");
    // 空会话只有占位卡：包围盒仍然成立（第一格）。
    let (x, _, w, h) = content_box(&Layout::default(), Some(&spot)).unwrap();
    assert_eq!((x, w, h), (PAD, CARD_W, CARD_H + layout::ROW_GAP + CARD_H));
}

/// 占位卡的链式连线接在锚点卡底边，落到占位卡顶边中缝。
#[test]
fn ghost_link_continues_the_chain() {
    let from = Placed {
        id: "t1".into(),
        col: 0,
        row: 1,
    };
    let spot = PendingSpot {
        col: 0,
        row: 2,
        anchor: Some(("t1".into(), LinkKind::Chain)),
    };
    let drawn = ghost_link(
        &from,
        &spot,
        &LinkKind::Chain,
        0,
        CARD_W + layout::COL_GAP,
        CARD_H + layout::ROW_GAP,
    );
    let row_step = CARD_H + layout::ROW_GAP;
    assert_eq!(
        drawn,
        DrawnLink::Chain {
            x: PAD + CARD_W / 2.0,
            y0: PAD + row_step + CARD_H,
            y1: PAD + 2.0 * row_step,
        }
    );
}

/// 摘要卡：分叉轮连到卡顶；展开时再从卡底连到第一张轮卡。
#[test]
fn summary_card_gets_fork_and_chain_links() {
    let layout = Layout {
        turns: vec![
            Placed {
                id: "t1".into(),
                col: 0,
                row: 1,
            },
            Placed {
                id: "b1#t1".into(),
                col: 1,
                row: 3,
            },
        ],
        summaries: vec![SummaryCard {
            branch: "br_1".into(),
            text: "结论".into(),
            col: 1,
            row: 2,
            expanded: true,
            turns: 1,
            anchor: Some("t1".into()),
        }],
        ..Layout::default()
    };
    let col_step = CARD_W + layout::COL_GAP;
    let row_step = CARD_H + layout::ROW_GAP;
    assert_eq!(
        summary_links(&layout, 0, col_step, row_step),
        vec![
            DrawnLink::Fork {
                sx: PAD + CARD_W,
                sy: PAD + row_step + CARD_H / 2.0,
                tx: PAD + col_step + CARD_W / 2.0,
                ty: PAD + row_step * 2.0,
            },
            DrawnLink::Chain {
                x: PAD + col_step + CARD_W / 2.0,
                y0: PAD + row_step * 2.0 + CARD_H,
                y1: PAD + row_step * 3.0,
            },
        ]
    );
}
