//! 主线学习：把「当前位置」锚回知识节点，给主干 agent 组规格教学上下文。
//!
//! 学习发生在主线上：本节 = `path_state.current_node_id` 指向的节点
//! （「开始学习」选节点、「下一节」按阅读序推进它，见 `chat/section.rs`）。
//! 主干轮据此注入教学段（learn）与规格段（spec）；支线（提问）不注入——
//! 它的上下文来自被分叉的那段对话本身。

use crate::chat::materials;
use crate::db::{ChapterSpecRow, MaterialRow, Snapshot};
use crate::run::CoursePaths;

/// 主线开讲的落笔提醒：连续多少个「只调工具、没写正文」的 step 后提醒。
///
/// 实测主线一轮可以查资料查到 34 步（19 分钟、60 次工具）才动笔；读到第 6 步
/// 材料已经够用，再查下去只是拖延。第 2 倍（12 步）再提醒一次，不硬拦工具。
pub const WRITE_NUDGE_AFTER_TOOL_STEPS: u32 = 6;

/// 第一次落笔提醒（装配方传给驱动器；措辞属于教学线，不属于驱动机制）。
pub const WRITE_NUDGE_FIRST: &str = "（系统提醒）你已经连续多步只调工具、还没有写正文。\
材料已经够用了——现在直接按「本节教学材料」开始写正文；\
只有正文里确实要引用的那一段材料才允许再读一次。";

/// 第二次落笔提醒（更直接）。
pub const WRITE_NUDGE_SECOND: &str = "（系统提醒）仍然没有正文。立刻停止调用工具，直接写正文。";

/// 主线学习的锚：当前位置 → 图谱节点。
pub struct LearningAnchor {
    /// 节点行 id。
    pub node_id: String,
}

/// 当前学习锚：`path_state` 的当前位置（缺省或指不到节点时为 `None`——不猜）。
pub fn current_anchor(snap: &Snapshot) -> Option<LearningAnchor> {
    let node = snap
        .nodes
        .iter()
        .find(|n| Some(&n.id) == snap.current_node_id.as_ref())?;
    Some(LearningAnchor {
        node_id: node.id.clone(),
    })
}

/// 组 `spec` 运行时段：规格全文 + 本节材料。
///
/// **不写节点名**：名字是图上的锚点键（骨架与当前位置在状态摘要里，那里才是它的家），
/// 教学材料只说这一节要教什么。
///
/// `spec` 为 `None`（该节点还没有分章规格）时给「明说没有」的最小段：
/// 教学姿态段（`learn`）照常生效，但不假装有规格可依。
pub fn spec_section(
    anchor: &LearningAnchor,
    snap: &Snapshot,
    spec: Option<&ChapterSpecRow>,
    materials_rows: &[MaterialRow],
    paths: &CoursePaths,
) -> String {
    let mut text = String::from("# 本节教学材料");
    if let Some(node) = snap.nodes.iter().find(|n| n.id == anchor.node_id) {
        text.push_str(&format!(
            "\n（深度 {}，依据等级 {}，生命周期 {}）",
            node.depth, node.evidence_grade, node.lifecycle
        ));
    }
    text.push('\n');

    match spec {
        Some(spec) => {
            text.push_str("\n## 分章规格\n");
            push_list(&mut text, "学习目标", &spec.objectives);
            push_list(&mut text, "讲什么", &spec.scope_in);
            push_list(
                &mut text,
                "不讲什么（mark_pending 记下后带过，不展开）",
                &spec.scope_out,
            );
            let prereq_labels: Vec<String> = spec
                .prereqs
                .iter()
                .filter_map(|id| snap.nodes.iter().find(|n| &n.id == id))
                .map(|n| n.label.clone())
                .collect();
            push_list(&mut text, "前置节点（先确认掌握）", &prereq_labels);
            let term_lines: Vec<String> = spec
                .terms
                .iter()
                .map(|name| match snap.terms.iter().find(|t| &t.term == name) {
                    Some(t) => match &t.definition {
                        Some(d) => format!("{}（{}：{d}）", t.term, t.familiarity),
                        None => format!("{}（{}）", t.term, t.familiarity),
                    },
                    None => format!("{name}（术语表未登记）"),
                })
                .collect();
            push_list(&mut text, "术语（按现有认识水平把握深浅）", &term_lines);
            if let Some(budget) = &spec.length_budget {
                text.push_str(&format!("- 篇幅预算：{budget}\n"));
            }
            push_list(
                &mut text,
                "验收点（逐个让学生复述或做出）",
                &spec.acceptance,
            );
        }
        None => text.push_str(
            "\n该节点还没有分章规格：按图谱里这一节的位置与前置关系即兴教学，别超出这支的范围。\n",
        ),
    }

    text.push('\n');
    text.push_str(&materials::section(materials_rows, paths));
    text
}

/// 一个小节的清单；空清单整节跳过（可选字段为空必须放行，校验器分层）。
fn push_list(text: &mut String, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    text.push_str(&format!("- {title}：\n"));
    for item in items {
        text.push_str(&format!("  - {item}\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{tests_fixture, ChapterSpecInput, StateDb};

    /// 真实落库路径造快照：夹具图谱 → SQLite（内存库）→ snapshot()。
    fn fixture() -> (StateDb, String, Snapshot) {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("Python").unwrap();
        db.insert_graph(&domain_id, &tests_fixture::sample_spec(), "gen")
            .unwrap();
        let snap = db.snapshot(&domain_id).unwrap();
        (db, domain_id, snap)
    }

    fn row_id(snap: &Snapshot, label: &str) -> String {
        snap.nodes
            .iter()
            .find(|n| n.label == label)
            .unwrap_or_else(|| panic!("夹具里应有节点 {label}"))
            .id
            .clone()
    }

    fn paths() -> CoursePaths {
        CoursePaths {
            fs_root: std::path::PathBuf::from("/tmp/ariadne-learn"),
            research: std::path::PathBuf::from("/tmp/ariadne-learn"),
        }
    }

    /// 当前位置（夹具图谱的建议起点是「语言基础」）解析成锚；指不到就 None。
    #[test]
    fn current_anchor_follows_the_path_state() {
        let (_, _, snap) = fixture();
        let anchor = current_anchor(&snap).expect("夹具落库后当前位置应是建议起点");
        assert_eq!(anchor.node_id, row_id(&snap, "语言基础"));

        let mut cleared = snap.clone();
        cleared.current_node_id = None;
        assert!(current_anchor(&cleared).is_none(), "没有位置就没有锚");

        let mut broken = snap.clone();
        broken.current_node_id = Some("nod_不存在".into());
        assert!(current_anchor(&broken).is_none(), "指不到节点就降级，不猜");
    }

    #[test]
    fn spec_section_renders_spec_terms_and_sources() {
        let (db, domain_id, snap) = fixture();
        let (a_id, b_id) = (row_id(&snap, "语言基础"), row_id(&snap, "标准库"));
        db.upsert_chapter_spec(
            &domain_id,
            &ChapterSpecInput {
                node_id: b_id.clone(),
                role: "节".into(),
                order_index: 1,
                objectives: vec!["能说出标准库解决什么".into()],
                scope_in: vec!["常用模块地图".into()],
                scope_out: vec!["各模块逐个精讲".into()],
                prereqs: vec![a_id.clone()],
                terms: vec!["venv".into(), "没登记的词".into()],
                evidence_ids: vec![],
                length_budget: Some("两天".into()),
                acceptance: vec!["用自己的话讲清标准库和语言核心的分工".into()],
                status: "ready".into(),
            },
        )
        .unwrap();

        let spec = db
            .list_chapter_specs(&domain_id)
            .unwrap()
            .into_iter()
            .find(|s| s.node_id == b_id)
            .unwrap();
        let anchor = LearningAnchor {
            node_id: row_id(&snap, "标准库"),
        };
        let materials_rows = db.materials_of_node(&a_id).unwrap();
        let text = spec_section(&anchor, &snap, Some(&spec), &materials_rows, &paths());

        assert!(text.starts_with("# 本节教学材料\n"), "标题不写节点名");
        assert!(
            !text.contains("节点定位"),
            "位置链已去掉：骨架与当前位置在状态摘要里，教学材料只说教什么"
        );
        assert!(text.contains("能说出标准库解决什么"));
        assert!(text.contains("各模块逐个精讲"), "不讲什么要出现");
        assert!(text.contains("- 语言基础"), "前置行 id 应翻回标签");
        assert!(
            text.contains("venv（没见过：每个项目一个独立包目录）"),
            "术语要带上现有认识水平与解释，实际：{text}"
        );
        assert!(text.contains("没登记的词（术语表未登记）"));
        assert!(text.contains("篇幅预算：两天"));
        assert!(text.contains("用自己的话讲清标准库和语言核心的分工"));
        assert!(
            text.contains("《官方 Tutorial》未标定位 · 依据：目录级"),
            "材料要带标题、定位与依据等级"
        );
        assert!(text.contains("网址：https://docs.python.org/3/tutorial/"));
    }

    #[test]
    fn spec_section_degrades_without_a_spec_and_skips_empty_blocks() {
        let (_, _, snap) = fixture();
        let a_id = row_id(&snap, "语言基础");
        let anchor = LearningAnchor { node_id: a_id };
        let text = spec_section(&anchor, &snap, None, &[], &paths());
        assert!(text.contains("还没有分章规格"), "明说没有，不假装有规格");
        assert!(!text.contains("学习目标"), "无规格时不出规格骨架");
        assert!(
            text.contains("本节没有登记材料"),
            "空材料要明说，不假装有材料"
        );
        assert!(!text.contains("语言基础"), "整段不出现节点名");
    }
}
