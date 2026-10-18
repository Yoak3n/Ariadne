//! 会话树投影的单测：切轮、按 seq 归属、子分支插点、无 `turn/end` 的轮。

use super::tests_fixture::{
    ask, branch_of, call, ev, ev_at, open, result, say, step_start, think, turn_end, turn_end_at,
    turn_of, turn_start, turn_start_at,
};
use super::*;
use cos::llm::{AssistantMessage, ContentBlock};
use cos::session::{SessionEventData, TurnEndReason};

/// 时长 = `turn/start` → 轮内最后一个事件（与 seq 区间同口径）；中断的轮也算。
#[test]
fn turn_duration_is_start_to_last_event() {
    let events = vec![
        turn_start_at(1, 1_000, None, 1),
        step_start(2, None, 1),
        say(3, None, 1, "第一答"),
        turn_end_at(4, 6_500, None, 1),
        // 没有 turn/end 的轮（中断 / 崩溃）：算到轮内最后一个事件
        turn_start_at(5, 10_000, None, 2),
        ev_at(
            6,
            12_500,
            None,
            SessionEventData::AssistantMessage {
                turn: 2,
                step: 1,
                message: AssistantMessage::new(vec![ContentBlock::Text {
                    text: "半句".into(),
                }]),
                usage: None,
            },
        ),
    ];
    let root = session_tree(&events);
    let trunk = branch_of(&root);

    let t1 = turn_of(&trunk.children[0]);
    assert_eq!(t1.duration_ms, Some(5_500), "turn/start → turn/end");
    let t2 = turn_of(&trunk.children[1]);
    assert_eq!(
        t2.duration_ms,
        Some(2_500),
        "没有 turn/end 就算到最后一个事件"
    );
}

#[test]
fn empty_session_is_a_bare_trunk() {
    let root = session_tree(&[]);
    let trunk = branch_of(&root);
    assert_eq!(trunk.id, TRUNK_ID);
    assert!(trunk.children.is_empty());
}

#[test]
fn turns_are_sliced_by_seq_range_and_carry_reply_and_end() {
    let events = vec![
        turn_start(1, None, 1),
        step_start(2, None, 1),
        ask(3, None, "主干第一问"),
        say(4, None, 1, "第一答"),
        turn_end(5, None, 1),
        turn_start(6, None, 2),
        step_start(7, None, 2),
        ask(8, None, "主干第二问"),
        say(9, None, 2, "第二答上"),
        say(10, None, 2, "第二答下"),
        turn_end(11, None, 2),
    ];
    let root = session_tree(&events);
    let trunk = branch_of(&root);
    assert_eq!(trunk.children.len(), 2);

    let t1 = turn_of(&trunk.children[0]);
    assert_eq!(t1.id, "trunk#t1");
    assert_eq!(t1.branch, TRUNK_ID);
    assert_eq!(t1.turn, Some(1));
    assert_eq!((t1.seq_start, t1.seq_end), (Some(1), Some(5)));
    // 主干轮的 user/message 是系统发的开讲指令，不投影成「你」那一行
    // （轮归属本身靠 seq 落在 [start, end] 内，见 t1 的区间断言；支线的 user 见下一条测试）
    assert_eq!(t1.user, None, "主干没有用户发言");
    assert_eq!(t1.reply.as_deref(), Some("第一答"));
    assert_eq!(t1.end.as_deref(), Some("completed"));

    let t2 = turn_of(&trunk.children[1]);
    assert_eq!(t2.turn, Some(2));
    assert_eq!(
        t2.reply.as_deref(),
        Some("第二答上\n\n第二答下"),
        "同一轮多个 step 的正文按序拼接"
    );
}

#[test]
fn child_branch_lands_under_the_turn_it_forked_from() {
    let events = vec![
        turn_start(1, None, 1),
        ask(2, None, "问一"),
        say(3, None, 1, "答一"),
        turn_end(4, None, 1),
        turn_start(5, None, 2),
        ask(6, None, "问二"),
        say(7, None, 2, "答二"),
        turn_end(8, None, 2),
        // 分叉点落在第一轮 [1,4] 内
        open(9, None, "br_1", None, 3, "装饰器"),
        turn_start(10, Some("br_1"), 3),
        ask(11, Some("br_1"), "支线问"),
        say(12, Some("br_1"), 3, "支线答"),
        turn_end(13, Some("br_1"), 3),
        // 分叉点落在第二轮 [5,8] 内
        open(14, None, "br_2", None, 7, "生成器"),
        turn_start(15, Some("br_2"), 4),
        turn_end(16, Some("br_2"), 4),
    ];
    let root = session_tree(&events);
    let trunk = branch_of(&root);
    assert_eq!(trunk.children.len(), 2, "主干下只该有两轮，子分支挂在轮下");

    let t1 = turn_of(&trunk.children[0]);
    let t2 = turn_of(&trunk.children[1]);
    let br1 = branch_of(&t1.children[0]);
    assert_eq!(br1.id, "br_1");
    assert_eq!(br1.label, "装饰器");
    assert_eq!(br1.fork_seq, 3);
    assert_eq!(branch_of(&t2.children[0]).id, "br_2");

    // 支线自己的轮：轮号用日志里的真实值（全局单调，支线里会跳号）
    let bt = turn_of(&br1.children[0]);
    assert_eq!(bt.id, "br_1#t3");
    assert_eq!(bt.branch, "br_1");
    assert_eq!(bt.user.as_deref(), Some("支线问"));
    assert_eq!(bt.reply.as_deref(), Some("支线答"));
}

#[test]
fn fork_before_any_turn_lands_before_the_first_turn() {
    let events = vec![
        // 空会话就岔了：fork_seq == 0，定位不到任何一轮
        open(1, None, "br_1", None, 0, "空会话"),
        turn_start(2, Some("br_1"), 1),
        ask(3, Some("br_1"), "支线问"),
        turn_end(4, Some("br_1"), 1),
        turn_start(5, None, 2),
        ask(6, None, "主干问"),
        turn_end(7, None, 2),
    ];
    let root = session_tree(&events);
    let trunk = branch_of(&root);
    assert_eq!(trunk.children.len(), 2);
    let br = branch_of(&trunk.children[0]);
    assert_eq!(br.id, "br_1", "定位不到插点的子分支排在轮之前");
    let t = turn_of(&trunk.children[1]);
    assert_eq!(t.turn, Some(2));
}

/// 回归（2026-10-13 用户实报）：两条**都挂在主干下**的支线，画布上一条跑到另一条上面。
///
/// 「在当前位置末尾开一条支线」拿到的 `fork_seq` 是会话最后一个事件的 seq——第二条支线
/// 拿到的正是**第一条支线的开启事件**，它不属于任何一轮。老口径（必须落在轮的区间内）
/// 把它判成「定位不到」而塞到第一轮之前（= 主干自身那一行），于是它比同级的那条高一行。
#[test]
fn fork_after_the_last_turn_lands_under_that_turn() {
    let events = vec![
        turn_start(1, None, 1),
        ask(2, None, "主干问"),
        turn_end(3, None, 1),
        // 第一条：显式从第 1 轮末尾分叉（轮卡片的「分支」传该轮 seq_end）
        open(4, None, "br_1", None, 3, "第一支"),
        // 第二条：没给分叉点 → 取会话末位，也就是上面那条 open 自己的 seq
        open(5, None, "br_2", None, 4, "第二支"),
    ];
    let root = session_tree(&events);
    let trunk = branch_of(&root);
    assert_eq!(
        trunk.children.len(),
        1,
        "主干下只该有一轮，两条支线都挂在它下面"
    );
    let t1 = turn_of(&trunk.children[0]);
    assert_eq!(t1.children.len(), 2, "两条支线是同级，都得挂在第 1 轮下");
    assert_eq!(branch_of(&t1.children[0]).id, "br_1", "按开枝顺序排");
    assert_eq!(branch_of(&t1.children[1]).id, "br_2");
}

#[test]
fn nested_branch_attaches_under_the_parent_branch_turn() {
    let events = vec![
        turn_start(1, None, 1),
        ask(2, None, "主干问"),
        turn_end(3, None, 1),
        open(4, None, "br_1", None, 2, "一层"),
        turn_start(5, Some("br_1"), 2),
        ask(6, Some("br_1"), "一层问"),
        turn_end(7, Some("br_1"), 2),
        // 在一层的轮内再岔一条：分叉点是**父分支（一层）**的 seq 空间
        open(8, Some("br_1"), "br_2", Some("br_1"), 6, "二层"),
        turn_start(9, Some("br_2"), 3),
        ask(10, Some("br_2"), "二层问"),
        turn_end(11, Some("br_2"), 3),
    ];
    let root = session_tree(&events);
    let t1 = turn_of(&branch_of(&root).children[0]);
    let br1 = branch_of(&t1.children[0]);
    assert_eq!(br1.id, "br_1");
    let bt = turn_of(&br1.children[0]);
    assert_eq!(bt.turn, Some(2));
    let br2 = branch_of(&bt.children[0]);
    assert_eq!(br2.id, "br_2", "二层应挂在它分叉的那一轮下（树深不限）");
    assert_eq!(turn_of(&br2.children[0]).user.as_deref(), Some("二层问"));
}

#[test]
fn turn_without_end_keeps_its_range_and_has_no_end_state() {
    let events = vec![
        turn_start(1, None, 1),
        step_start(2, None, 1),
        ask(3, None, "问"),
        say(4, None, 1, "半句就断了"),
    ];
    let root = session_tree(&events);
    let t = turn_of(&branch_of(&root).children[0]);
    assert_eq!(t.end, None);
    assert_eq!(t.seq_end, Some(4), "没有 turn/end 时后界取轮内最后一个事件");
    assert_eq!(t.reply.as_deref(), Some("半句就断了"));
}

#[test]
fn failed_turn_keeps_the_error_message_as_detail() {
    let events = vec![
        turn_start(1, None, 1),
        ev(
            2,
            None,
            SessionEventData::TurnEnd {
                turn: 1,
                reason: TurnEndReason::Error {
                    message: "模型炸了".into(),
                },
            },
        ),
    ];
    let root = session_tree(&events);
    let t = turn_of(&branch_of(&root).children[0]);
    assert_eq!(t.end.as_deref(), Some("error"));
    assert_eq!(t.end_detail.as_deref(), Some("模型炸了"));
}

/// IPC 线上形状：键名必须与 `src/shared/types.ts` 的 `SessionNode` 镜像一致。
///
/// 镜像检查（`pnpm check:types`）只比「名字 + 类型」，serde 的 `rename` 它看不见——
/// 所以这里用一次真实序列化把形状钉住：两种节点的键、`kind` 取值、
/// 以及空值是 `null` 而不是「缺字段」。
#[test]
fn wire_shape_matches_the_ts_mirror() {
    let events = vec![
        turn_start(1, None, 1),
        ask(2, None, "问"),
        say(3, None, 1, "答"),
        turn_end(4, None, 1),
    ];
    let json = serde_json::to_value(session_tree(&events)).unwrap();

    // 主干（分支节点）
    assert_eq!(json["kind"], "branch");
    assert_eq!(json["id"], "trunk");
    assert_eq!(json["label"], "trunk");
    assert_eq!(
        json["closed"],
        serde_json::Value::Null,
        "空值必须是 null，不是缺字段"
    );
    assert_eq!(json["resumed"], false);
    assert_eq!(json["turn"], serde_json::Value::Null);

    // 一轮（轮节点）
    let turn = &json["children"][0];
    assert_eq!(turn["kind"], "turn");
    assert_eq!(turn["id"], "trunk#t1");
    assert_eq!(turn["branch"], "trunk");
    assert_eq!(turn["turn"], 1);
    assert_eq!(
        turn["user"],
        serde_json::Value::Null,
        "主干轮没有「你」那一行：开讲指令不投影（空值必须是 null，不是缺字段）"
    );
    assert_eq!(turn["reply"], "答");
    assert_eq!(turn["end"], "completed");
    assert_eq!(turn["seq_start"], 1);
    assert_eq!(turn["seq_end"], 4);
    assert_eq!(
        turn["duration_ms"],
        serde_json::Value::Null,
        "时长键必须在（夹具事件没时间戳 → null，不是缺字段）"
    );
    assert!(turn["children"].as_array().unwrap().is_empty());

    // 步明细（折叠层）：轮上是数组（这一轮没有可折的步就是空数组，键必须在），
    // 分支节点上同样是空数组——前端按 `steps` 渲染折叠行，缺键就是形状漂移。
    assert!(
        json["steps"].as_array().unwrap().is_empty(),
        "分支节点没有步"
    );
    assert!(turn["steps"].as_array().unwrap().is_empty());

    // 有工具调用的一轮：键名与取值逐个钉住（TS 镜像看不见 serde 的字段名）
    let with_steps = vec![
        turn_start(1, None, 1),
        think(2, None, 1, 1, "想了"),
        call(3, None, 1, 1, "c1", "view_tree", "{}"),
        result(4, None, 1, 1, "c1", "结果", false),
        turn_end(5, None, 1),
    ];
    let json = serde_json::to_value(session_tree(&with_steps)).unwrap();
    let step = &json["children"][0]["steps"][0];
    assert_eq!(step["step"], 1);
    assert_eq!(step["thinking"], "想了");
    assert_eq!(step["calls"][0]["id"], "c1");
    assert_eq!(step["calls"][0]["name"], "view_tree");
    assert_eq!(step["calls"][0]["arguments"], "{}");
    assert_eq!(step["calls"][0]["result"], "结果");
    assert_eq!(step["calls"][0]["error"], false);
}
