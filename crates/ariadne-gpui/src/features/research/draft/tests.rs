//! 框架草稿树的编辑语义（换父防环 / 深度预算 / 同级顺序 / 契约回写）。

use ariadne_pipeline::research::{FrameworkDraft, FrameworkNode as SpecNode};

use super::*;

fn draft() -> FrameworkDraft {
    FrameworkDraft {
        title: "异步编程".into(),
        root: SpecNode {
            label: "异步编程".into(),
            children: vec![
                SpecNode {
                    label: "事件循环".into(),
                    children: vec![],
                },
                SpecNode {
                    label: "协程".into(),
                    children: vec![SpecNode {
                        label: "async/await".into(),
                        children: vec![],
                    }],
                },
            ],
        },
        notes: String::new(),
    }
}

fn tree() -> DraftTree {
    DraftTree::from_framework(&draft())
}

#[test]
fn round_trips_through_the_contract() {
    let tree = tree();
    let back = tree.to_framework().unwrap();
    assert_eq!(back.title, "异步编程");
    assert_eq!(back.root.children.len(), 2);
    assert_eq!(back.root.children[1].children[0].label, "async/await");
}

#[test]
fn add_child_and_sibling_keep_order() {
    let mut tree = tree();
    let root = tree.root.id.clone();
    let coroutine = tree.root.children[1].id.clone();
    let child = tree.add_child(&coroutine, "任务").unwrap();
    assert_eq!(tree.parent_of(&child).unwrap().label, "协程");

    let sibling = tree.add_sibling(&coroutine, "调度器").unwrap();
    let labels: Vec<&str> = tree
        .root
        .children
        .iter()
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(labels, ["事件循环", "协程", "调度器"]);
    assert_eq!(tree.root.children[2].id, sibling);
    assert!(tree.add_sibling(&root, "根的同级").is_err());
}

#[test]
fn reparent_rejects_cycles_and_depth_over_limit() {
    let mut tree = tree();
    let root = tree.root.id.clone();
    let coroutine = tree.root.children[1].id.clone();
    let a1 = tree.root.children[0].id.clone();
    let descendant = tree.root.children[1].children[0].id.clone();

    assert!(tree.reparent(&root, &coroutine).is_err(), "根不能动");
    assert!(
        tree.reparent(&coroutine, &descendant).is_err(),
        "不能挂到后代"
    );

    // 造一条 4 层链，再把一个 2 层子树挂到第 4 层 → 超过 5 层。
    let deep = tree.add_child(&root, "第二层").unwrap();
    let deep2 = tree.add_child(&deep, "第三层").unwrap();
    let deep3 = tree.add_child(&deep2, "第四层").unwrap();
    assert!(
        tree.reparent(&coroutine, &deep3).is_err(),
        "移动后子树会超过 5 层"
    );
    // 挂到较浅的位置则合法。
    tree.reparent(&coroutine, &a1).unwrap();
    assert_eq!(tree.parent_of(&coroutine).unwrap().id, a1);
}

#[test]
fn remove_deletes_the_subtree_but_not_the_root() {
    let mut tree = tree();
    let coroutine = tree.root.children[1].id.clone();
    tree.remove(&coroutine).unwrap();
    assert_eq!(tree.root.children.len(), 1);
    assert!(tree.find(&coroutine).is_none());
    assert!(tree.remove(&tree.root.id.clone()).is_err());
}

#[test]
fn move_before_reorders_only_within_the_same_parent() {
    let mut tree = tree();
    let root = tree.root.id.clone();
    let first = tree.root.children[0].id.clone();
    let second = tree.root.children[1].id.clone();
    tree.move_before(&second, &first).unwrap();
    assert_eq!(tree.root.children[0].id, second);
    let child = tree.add_child(&first, "子").unwrap();
    assert!(
        tree.move_before(&child, &second).is_err(),
        "跨父排序应拒（先 reparent）"
    );
    tree.move_to_end(&second).unwrap();
    assert_eq!(tree.root.children.last().unwrap().id, second);
    let _ = root;
}

#[test]
fn move_sibling_swaps_and_stops_at_edges() {
    let mut tree = tree();
    let first = tree.root.children[0].id.clone();
    let second = tree.root.children[1].id.clone();
    assert!(tree.move_sibling(&second, true));
    assert_eq!(tree.root.children[0].id, second);
    assert!(!tree.move_sibling(&second, true), "已经在最前");
    assert!(tree.move_sibling(&second, false));
    assert_eq!(tree.root.children[0].id, first);
    assert!(!tree.move_sibling(&second, false), "已经在最后");
}

#[test]
fn rename_rejects_empty_and_outline_is_indented() {
    let mut tree = tree();
    let id = tree.root.children[0].id.clone();
    tree.rename(&id, "  事件循环模型  ").unwrap();
    assert_eq!(tree.find(&id).unwrap().label, "事件循环模型");
    assert!(tree.rename(&id, " ").is_err());
    assert!(tree.to_outline_text().contains("  - 协程"));
}

#[test]
fn duplicate_labels_are_rejected_when_writing_back() {
    let mut tree = tree();
    let id = tree.root.children[0].id.clone();
    tree.rename(&id, "协程").unwrap();
    assert!(tree.to_framework().is_err(), "节点名重复应拒");
}
