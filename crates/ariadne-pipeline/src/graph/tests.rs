//! 图谱契约与校验器的关键路径单测。

use super::{parse_graph, validate, validate_with, GraphLimits};

/// 构造一个合规小图（5 分支、23 节点、含五条指引）。
fn ok_spec_json() -> String {
    let mut nodes = Vec::new();
    // 根 + 5 分支 + 5 指引 + 4×3 叶 = 23
    nodes.push(r#"{"id":"R","label":"Python 入门","depth":1,"evidence":"属推断待验"}"#.to_string());
    let branches = [
        "A 环境与工具",
        "B 语言核心",
        "C 标准库",
        "D 工程化",
        "E 应用方向",
    ];
    for (i, b) in branches.iter().enumerate() {
        nodes.push(format!(
            r#"{{"id":"B{i}","label":"{b}","parent":"R","depth":2,"tier":"学习","evidence":"属推断待验"}}"#
        ));
    }
    // A 下 5 条指引 + 其余分支各 3 叶
    let guides = [
        "安装 Python",
        "编辑器 IDE",
        "终端基础",
        "venv 与 pip",
        "Git 基础",
    ];
    for (i, g) in guides.iter().enumerate() {
        nodes.push(format!(
            r#"{{"id":"G{i}","label":"{g}","parent":"B0","depth":3,"tier":"指引","evidence":"属推断待验"}}"#
        ));
    }
    for b in 1..5 {
        for i in 0..3 {
            nodes.push(format!(
                r#"{{"id":"N{b}-{i}","label":"叶{b}-{i}","parent":"B{b}","depth":3,"tier":"学习","evidence":"仅联网源"}}"#
            ));
        }
    }
    format!(
        r#"{{"nodes":[{}],"edges":[{{"pre":"G0","suc":"G1"}}],"terms":[{{"term":"venv","familiarity":"没见过","node":"G3"}}],"path":["G0","G1"]}}"#,
        nodes.join(",")
    )
}

#[test]
fn parses_and_validates_ok_graph() {
    let text = format!("前置说明。\n```json\n{}\n```\n收尾。", ok_spec_json());
    let spec = parse_graph(&text).unwrap();
    let v = validate(&spec);
    assert!(v.is_empty(), "violations: {v:?}");
}

/// 默认三层之外允许**按需**多一层：某个叶子下再挂一个第 4 层节点仍合规。
#[test]
fn allows_a_fourth_level_when_a_branch_needs_it() {
    let mut graph: serde_json::Value = serde_json::from_str(&ok_spec_json()).unwrap();
    graph["nodes"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "D4",
            "label": "细分条目",
            "parent": "N1-0",
            "depth": 4,
            "tier": "学习",
            "evidence": "属推断待验"
        }));
    let text = format!("```json\n{graph}\n```");
    let spec = parse_graph(&text).unwrap();
    let v = validate(&spec);
    assert!(v.is_empty(), "第 4 层应按需放行：{v:?}");
    assert_eq!(spec.nodes.len(), 24, "夹具节点数固定；第 4 层按需放行");
}

/// 默认三层之外，按需最多细分到第 5 层。
#[test]
fn allows_a_fifth_level_when_a_branch_needs_it() {
    let mut graph: serde_json::Value = serde_json::from_str(&ok_spec_json()).unwrap();
    let nodes = graph["nodes"].as_array_mut().unwrap();
    nodes.push(serde_json::json!({
        "id": "D4",
        "label": "第四层",
        "parent": "N1-0",
        "depth": 4,
        "evidence": "属推断待验"
    }));
    nodes.push(serde_json::json!({
        "id": "D5",
        "label": "第五层",
        "parent": "D4",
        "depth": 5,
        "evidence": "属推断待验"
    }));
    let text = format!("```json\n{graph}\n```");
    let spec = parse_graph(&text).unwrap();
    let v = validate(&spec);
    assert!(v.is_empty(), "第 5 层应按需放行：{v:?}");
}

/// 第 6 层仍然拒：上限是 5，不是无限细分。
#[test]
fn rejects_a_sixth_level() {
    let mut graph: serde_json::Value = serde_json::from_str(&ok_spec_json()).unwrap();
    let nodes = graph["nodes"].as_array_mut().unwrap();
    nodes.push(serde_json::json!({
        "id": "D4",
        "label": "第四层",
        "parent": "N1-0",
        "depth": 4,
        "evidence": "属推断待验"
    }));
    nodes.push(serde_json::json!({
        "id": "D5",
        "label": "第五层",
        "parent": "D4",
        "depth": 5,
        "evidence": "属推断待验"
    }));
    nodes.push(serde_json::json!({
        "id": "D6",
        "label": "第六层",
        "parent": "D5",
        "depth": 6,
        "evidence": "属推断待验"
    }));
    let text = format!("```json\n{graph}\n```");
    let spec = parse_graph(&text).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("> 5")), "{v:?}");
}

/// 指引组不是硬性要求：没有【指引】级节点、没有环境与工具条目也必须通过
/// （否则非 Python 领域会被写死的 `venv|pip` 误判）。
#[test]
fn guidance_group_is_optional() {
    let json = ok_spec_json().replace(r#""tier":"指引""#, r#""tier":"学习""#);
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.is_empty(), "violations: {v:?}");
}

/// 多个围栏块：取最后一个可解析的正文块，而不是前面的示例块。
#[test]
fn parses_last_json_block_not_example() {
    let example = "```json\n{\"nodes\":[]}\n```";
    let real = format!("```json\n{}\n```", ok_spec_json());
    let text = format!("先给示例：\n{example}\n正文：\n{real}\n");
    let spec = parse_graph(&text).unwrap();
    assert_eq!(spec.nodes.len(), 23, "应取正文块（23 节点），而不是示例块");
    assert!(spec.nodes.iter().any(|n| n.id == "R"));
}

/// 边类型必须落在 schema 词表内——否则校验通过、落库事务失败，
/// 这条可修的错误会落进不可打回的 BuildOutcome::Failed。
#[test]
fn rejects_edge_kind_outside_vocabulary() {
    let json = ok_spec_json().replace(
        r#""edges":[{"pre":"G0","suc":"G1"}]"#,
        r#""edges":[{"pre":"G0","suc":"G1","kind":"依赖"}]"#,
    );
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("类型非法")), "{v:?}");
}

/// 词表内的 related 放行（与 schema edge.kind 的 CHECK 对齐）。
#[test]
fn accepts_related_edge_kind() {
    let json = ok_spec_json().replace(
        r#""edges":[{"pre":"G0","suc":"G1"}]"#,
        r#""edges":[{"pre":"G0","suc":"G1","kind":"related"}]"#,
    );
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.is_empty(), "{v:?}");
}

/// `related` 是横向关联，允许成环；`prereq` 仍必须是 DAG。
#[test]
fn related_edges_may_cycle_but_prereq_may_not() {
    let related = ok_spec_json().replace(
        r#""edges":[{"pre":"G0","suc":"G1"}]"#,
        r#""edges":[{"pre":"G0","suc":"G1","kind":"related"},
                    {"pre":"G1","suc":"G0","kind":"related"}]"#,
    );
    let spec = parse_graph(&format!("```json\n{related}\n```")).unwrap();
    assert!(validate(&spec).is_empty(), "related 环不该被 DAG 误杀");

    let prereq = ok_spec_json().replace(
        r#""edges":[{"pre":"G0","suc":"G1"}]"#,
        r#""edges":[{"pre":"G0","suc":"G1","kind":"prereq"},
                    {"pre":"G1","suc":"G0","kind":"prereq"}]"#,
    );
    let spec = parse_graph(&format!("```json\n{prereq}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("前置边存在环")), "{v:?}");
}

#[test]
fn rejects_branch_count_and_depth() {
    let mut spec = parse_graph(&format!("```json\n{}\n```", ok_spec_json())).unwrap();
    spec.nodes
        .retain(|n| n.id != "B4" && n.parent.as_deref() != Some("B4"));
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("一级分支数")), "{v:?}");
}

#[test]
fn rejects_bad_evidence_vocab() {
    let json = ok_spec_json().replace(r#""evidence":"仅联网源""#, r#""evidence":"A""#);
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("依据等级非法")), "{v:?}");
}

#[test]
fn optional_new_fields_may_be_omitted() {
    // 契约新增字段全部可选：老形状（无 sources/prereqs/path_entries）必须照过
    let spec = parse_graph(&format!("```json\n{}\n```", ok_spec_json())).unwrap();
    assert!(spec.sources.is_empty());
    assert!(spec.path_entries.is_empty());
    assert!(spec.terms.iter().all(|t| t.prereqs.is_empty()));
    assert!(validate(&spec).is_empty());
}

#[test]
fn rejects_malformed_new_fields_only_when_written() {
    let json = ok_spec_json().replace(
        r#""path":["G0","G1"]"#,
        r#""path":["G0"],"sources":[{"id":"S1","title":"x","grade":"野路子","fingerprint":""}]"#,
    );
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("等级非法")), "{v:?}");
    assert!(v.iter().any(|x| x.contains("缺指纹")), "{v:?}");
}

#[test]
fn rejects_term_source_not_in_source_list() {
    let json = ok_spec_json().replace(
        r#""terms":[{"term":"venv","familiarity":"没见过","node":"G3"}]"#,
        r#""terms":[{"term":"venv","familiarity":"没见过","node":"G3","source":"S9"}],
           "sources":[{"id":"S1","title":"官方教程","grade":"目录级","fingerprint":"toc"}]"#,
    );
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("不在来源清单")), "{v:?}");
}

/// 同名 label 必须拒：节点名是卡片 / 术语 / 待补的锚点键，重名会让「锚到哪个节点」不确定
/// （写侧与读侧曾各有一套语义：后到覆盖 vs 先到先得）。
#[test]
fn rejects_duplicate_labels() {
    let mut spec = parse_graph(&format!("```json\n{}\n```", ok_spec_json())).unwrap();
    let first = spec.nodes[1].label.clone();
    spec.nodes[2].label = first;
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("节点名重复")), "{v:?}");
}

/// 用户框架不套生成期的 5–8 分支：分支数由用户决定。
#[test]
fn user_shaped_limits_skip_branch_count() {
    let spec = parse_graph(
        r#"```json
{"nodes":[
    {"id":"R","label":"课程","depth":1,"evidence":"属推断待验"},
    {"id":"A","label":"章一","parent":"R","depth":2,"evidence":"属推断待验"},
    {"id":"B","label":"章二","parent":"R","depth":2,"evidence":"属推断待验"}
]}
```"#,
    )
    .unwrap();
    assert!(
        validate(&spec)
            .iter()
            .any(|violation| violation.contains("一级分支数")),
        "默认限制会拒 2 个分支"
    );
    let relaxed = validate_with(&spec, GraphLimits::user_shaped());
    assert!(
        !relaxed
            .iter()
            .any(|violation| violation.contains("一级分支数")),
        "用户框架模式不校验分支数：{relaxed:?}"
    );
}
