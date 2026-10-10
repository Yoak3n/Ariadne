//! 图谱契约与校验器的关键路径单测。

use super::{parse_graph, validate};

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

#[test]
fn rejects_missing_git_guidance() {
    let json = ok_spec_json().replace("Git 基础", "版本管理");
    let spec = parse_graph(&format!("```json\n{json}\n```")).unwrap();
    let v = validate(&spec);
    assert!(v.iter().any(|x| x.contains("指引组缺项: /Git/")), "{v:?}");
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
