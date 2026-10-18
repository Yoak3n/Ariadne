//! 学习状态库**写侧**：运行期路径记录 + 节点轻编辑 + 卡片处置。
//!
//! 全是**用户侧**操作（agent 侧门槛在管线 crate 的 `write_card`）。
//! 本层只做「打开库 + 转调」，门槛与业务判定都在 `ariadne_pipeline::db`。

use std::path::Path;

use super::learning_state::{open, resolve_domain_row};

// ───────────────────────── 路径过程记录 ─────────────────────────

/// 新增一条路径过程记录（岔路 / 待补）；返回记录行 id。
pub fn add_path_entry(
    path: &Path,
    domain: Option<&str>,
    kind: &str,
    node_id: Option<&str>,
    note: &str,
) -> Result<String, String> {
    let db = open(path)?;
    let id = resolve_domain_row(&db, domain)?;
    db.add_path_entry(&id, kind, node_id, note)
}

/// 标记一条路径记录已解决；返回是否命中未解决记录。
pub fn resolve_path_entry(path: &Path, entry_id: &str) -> Result<bool, String> {
    open(path)?.resolve_path_entry(entry_id)
}

// ───────────────────────── 节点轻编辑（设计 5.3） ─────────────────────────

/// 重命名节点。
pub fn rename_node(path: &Path, node_id: &str, label: &str) -> Result<(), String> {
    open(path)?.rename_node(node_id, label)
}

/// 改挂载位置（`parent_id` 为 None = 挂到根）。
pub fn reparent_node(path: &Path, node_id: &str, parent_id: Option<&str>) -> Result<(), String> {
    open(path)?.reparent_node(node_id, parent_id)
}

/// 同级上移 / 下移（手排顺序）；返回是否真的动了。
pub fn move_node(path: &Path, node_id: &str, direction: &str) -> Result<bool, String> {
    open(path)?.move_sibling(node_id, direction)
}

/// 同级拖拽落位：把节点挪到兄弟 `before` 前面（`None` = 同级末尾）。
pub fn move_node_before(path: &Path, node_id: &str, before: Option<&str>) -> Result<bool, String> {
    open(path)?.move_sibling_before(node_id, before)
}

/// 设置节点生命周期（标记「我懂了」即往前推一档）。
pub fn set_node_lifecycle(path: &Path, node_id: &str, lifecycle: &str) -> Result<(), String> {
    open(path)?.set_node_lifecycle(node_id, lifecycle)
}

/// 撤下节点（可恢复）。
pub fn retire_node(path: &Path, node_id: &str, reason: &str) -> Result<(), String> {
    open(path)?.retire_node(node_id, reason)
}

/// 恢复撤下的节点。
pub fn restore_node(path: &Path, node_id: &str) -> Result<bool, String> {
    open(path)?.restore_node(node_id)
}

// ───────────────────────── 卡片处置（设计 5.4） ─────────────────────────

/// 改卡片的一句话表述。
pub fn update_card_one_line(path: &Path, card_id: &str, one_line: &str) -> Result<(), String> {
    open(path)?.update_card_one_line(card_id, one_line)
}

/// 设置卡片疑问标记。
pub fn set_card_doubt(path: &Path, card_id: &str, doubt: bool) -> Result<(), String> {
    open(path)?.set_card_doubt(card_id, doubt)
}

/// 撤下卡片（可恢复）。
pub fn retire_card(path: &Path, card_id: &str, reason: &str) -> Result<(), String> {
    open(path)?.retire_card(card_id, reason)
}

/// 恢复撤下的卡片。
pub fn restore_card(path: &Path, card_id: &str) -> Result<bool, String> {
    open(path)?.restore_card(card_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::learning_state::{snapshot, trash};
    use ariadne_pipeline::db::StateDb;

    fn temp_db(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ariadne-edit-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        let db = StateDb::open(&path).unwrap();
        db.ensure_domain("Python").unwrap();
        path
    }

    #[test]
    fn runtime_path_entry_round_trip() {
        let path = temp_db("entry");

        let id = add_path_entry(&path, None, "pending", None, "补个例子").unwrap();
        assert!(id.starts_with("pth_"));
        assert_eq!(snapshot(&path, None).unwrap().path_entries.len(), 1);

        assert!(resolve_path_entry(&path, &id).unwrap());
        assert!(snapshot(&path, None).unwrap().path_entries[0]
            .resolved_at
            .is_some());
        // 类型门槛在 db 层，core 只透传错误
        assert!(add_path_entry(&path, None, "乱写", None, "x").is_err());
    }

    #[test]
    fn node_edit_wrappers_reach_the_db() {
        let path = temp_db("node");
        // 造两个同级节点：直接借 db 层落一张最小图（根下 甲 / 乙）
        let (node_id, sibling_id) = {
            let db = StateDb::open(&path).unwrap();
            let dom = db.resolve_domain_id(None).unwrap().unwrap();
            let spec: ariadne_pipeline::graph::GraphSpec = serde_json::from_str(
                r#"{"nodes":[{"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
                             {"id":"A","label":"甲","parent":"R","depth":2,"evidence":"属推断待验"},
                             {"id":"B","label":"乙","parent":"R","depth":2,"evidence":"属推断待验"}]}"#,
            )
            .unwrap();
            let g = db.insert_graph(&dom, &spec, "gen").unwrap();
            (
                g.label_ids.get("甲").unwrap().clone(),
                g.label_ids.get("乙").unwrap().clone(),
            )
        };

        rename_node(&path, &node_id, "甲改名").unwrap();
        set_node_lifecycle(&path, &node_id, "学习中").unwrap();
        let snap = snapshot(&path, None).unwrap();
        let n = snap.nodes.iter().find(|n| n.id == node_id).unwrap();
        assert_eq!(n.label, "甲改名");
        assert_eq!(n.lifecycle, "学习中");

        // 拖拽落位：乙挪到甲前；跨父门槛（甲一不存在，这里用"落点是自己"的 no-op 兜底）
        assert!(move_node_before(&path, &sibling_id, Some(&node_id)).unwrap());
        let labels: Vec<String> = snapshot(&path, None)
            .unwrap()
            .nodes
            .into_iter()
            .map(|n| n.label)
            .collect();
        assert_eq!(labels, vec!["根", "乙", "甲改名"]);

        retire_node(&path, &node_id, "撤了").unwrap();
        assert_eq!(trash(&path, None).unwrap().nodes.len(), 1);
        assert!(restore_node(&path, &node_id).unwrap());
        assert!(trash(&path, None).unwrap().nodes.is_empty());
    }

    #[test]
    fn card_edit_wrappers_reach_the_db() {
        let path = temp_db("card");
        let card_id = {
            use ariadne_agent::domain::CardRecord;
            let db = StateDb::open(&path).unwrap();
            let dom = db.resolve_domain_id(None).unwrap().unwrap();
            db.flush_cards(
                &dom,
                &[CardRecord {
                    concept: "装饰器".into(),
                    one_line: "给函数套壳".into(),
                    anchor_node: "不存在的节点".into(),
                    origin: "初始生成".into(),
                    reason: "新概念".into(),
                    creator_role: "gen".into(),
                    creator_turn: 1,
                    creator_branch: None,
                }],
                &std::collections::HashMap::new(),
            )
            .unwrap();
            db.snapshot(&dom).unwrap().cards[0].id.clone()
        };

        update_card_one_line(&path, &card_id, "改过的一句话").unwrap();
        set_card_doubt(&path, &card_id, true).unwrap();
        let c = &snapshot(&path, None).unwrap().cards[0];
        assert_eq!(c.one_line, "改过的一句话");
        assert_eq!(c.doubt_flag, 1);

        retire_card(&path, &card_id, "过时了").unwrap();
        assert_eq!(trash(&path, None).unwrap().cards.len(), 1);
        assert!(restore_card(&path, &card_id).unwrap());
        assert!(trash(&path, None).unwrap().cards.is_empty());
    }
}
