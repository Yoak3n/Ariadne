//! 测试夹具：样例图谱与卡片（`tests` / `tests_edit` 共用）。

use crate::graph::GraphSpec;
use ariadne_agent::domain::CardRecord;

/// 含来源、术语前置、路径记录的完整形状。
pub(crate) fn sample_spec() -> GraphSpec {
    serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"Python 入门","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"语言基础","parent":"R","depth":2,"evidence":"锚定依据","sources":["S1"]},
             {"id":"B","label":"标准库","parent":"R","depth":2,"evidence":"仅联网源"}],
           "edges":[{"pre":"A","suc":"B"}],
           "terms":[{"term":"venv","aliases":["virtualenv"],"definition":"每个项目一个独立包目录","familiarity":"没见过","node":"A","source":"S1"},
                    {"term":"pip","familiarity":"没见过","node":"A","prereqs":["venv"]}],
           "path":["A"],
           "sources":[{"id":"S1","title":"官方 Tutorial","url":"https://docs.python.org/3/tutorial/",
                       "grade":"目录级","fingerprint":"toc-v1"}],
           "path_entries":[{"kind":"pending","node":"B","note":"标准库待展开"}]}"#,
    )
    .unwrap()
}

/// 三层小树：R → {甲 → 甲一, 乙 → 乙一}
pub(super) fn tree_spec() -> GraphSpec {
    serde_json::from_str(
        r#"{"nodes":[
             {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
             {"id":"A","label":"甲","parent":"R","depth":2,"evidence":"属推断待验"},
             {"id":"A1","label":"甲一","parent":"A","depth":3,"evidence":"属推断待验"},
             {"id":"B","label":"乙","parent":"R","depth":2,"evidence":"属推断待验"},
             {"id":"B1","label":"乙一","parent":"B","depth":3,"evidence":"属推断待验"}]}"#,
    )
    .unwrap()
}

/// 两张同理由的卡（分布用例）。
pub(super) fn sample_cards() -> Vec<CardRecord> {
    vec![card("装饰器", "语言基础", 1), card("推导式", "语言基础", 2)]
}

/// 单张卡。
pub(super) fn card(concept: &str, anchor: &str, turn: u32) -> CardRecord {
    CardRecord {
        concept: concept.into(),
        one_line: "一句话".into(),
        anchor_node: anchor.into(),
        origin: "初始生成".into(),
        reason: "新概念".into(),
        creator_role: "gen".into(),
        creator_turn: turn,
        creator_branch: None,
    }
}

/// 落库后按标签取节点行 id。
pub(super) fn row_of(g: &super::GraphInsert, label: &str) -> String {
    g.label_ids.get(label).expect("标签应已落库").clone()
}
