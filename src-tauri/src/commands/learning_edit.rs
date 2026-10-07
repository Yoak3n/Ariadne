//! 学习状态**写侧** IPC 命令：路径记录 + 节点轻编辑（设计 5.3）+ 卡片处置（设计 5.4）。
//!
//! 全是薄适配：解析库路径 → 调 [`crate::core::learning_edit`] → 回结果。
//! 门槛（词表、深度预算、防环、防孤儿）都在管线 crate 的 db 层。

use crate::core::learning_edit;

use super::learning::resolve_db;

// ───────────────────────── 路径过程记录 ─────────────────────────

/// 新增一条路径过程记录（岔路 / 待补）；返回记录行 id。
#[tauri::command]
pub fn learning_add_path_entry(
    db: Option<String>,
    domain: Option<String>,
    kind: String,
    node_id: Option<String>,
    note: String,
) -> Result<String, String> {
    learning_edit::add_path_entry(
        &resolve_db(db),
        domain.as_deref(),
        &kind,
        node_id.as_deref(),
        &note,
    )
}

/// 标记一条路径记录已解决；返回是否命中未解决记录。
#[tauri::command]
pub fn learning_resolve_path_entry(db: Option<String>, entry_id: String) -> Result<bool, String> {
    learning_edit::resolve_path_entry(&resolve_db(db), &entry_id)
}

// ───────────────────────── 节点轻编辑（设计 5.3） ─────────────────────────

/// 重命名节点。
#[tauri::command]
pub fn learning_rename_node(
    db: Option<String>,
    node_id: String,
    label: String,
) -> Result<(), String> {
    learning_edit::rename_node(&resolve_db(db), &node_id, &label)
}

/// 改挂载位置（`parentId` 传 null 即挂到根）。
#[tauri::command]
pub fn learning_reparent_node(
    db: Option<String>,
    node_id: String,
    parent_id: Option<String>,
) -> Result<(), String> {
    learning_edit::reparent_node(&resolve_db(db), &node_id, parent_id.as_deref())
}

/// 同级上移 / 下移（手排顺序；`direction` = `up` / `down`）；返回是否真的动了。
#[tauri::command]
pub fn learning_move_node(
    db: Option<String>,
    node_id: String,
    direction: String,
) -> Result<bool, String> {
    learning_edit::move_node(&resolve_db(db), &node_id, &direction)
}

/// 同级拖拽落位：把节点挪到兄弟 `beforeId` 前面（null = 同级末尾）；返回是否真的动了。
#[tauri::command]
pub fn learning_move_sibling_before(
    db: Option<String>,
    node_id: String,
    before_id: Option<String>,
) -> Result<bool, String> {
    learning_edit::move_node_before(&resolve_db(db), &node_id, before_id.as_deref())
}

/// 设置节点生命周期（标记「我懂了」即往前推一档）。
#[tauri::command]
pub fn learning_set_node_lifecycle(
    db: Option<String>,
    node_id: String,
    lifecycle: String,
) -> Result<(), String> {
    learning_edit::set_node_lifecycle(&resolve_db(db), &node_id, &lifecycle)
}

/// 撤下节点（可恢复）。
#[tauri::command]
pub fn learning_retire_node(
    db: Option<String>,
    node_id: String,
    reason: String,
) -> Result<(), String> {
    learning_edit::retire_node(&resolve_db(db), &node_id, &reason)
}

/// 恢复撤下的节点。
#[tauri::command]
pub fn learning_restore_node(db: Option<String>, node_id: String) -> Result<bool, String> {
    learning_edit::restore_node(&resolve_db(db), &node_id)
}

// ───────────────────────── 卡片处置（设计 5.4） ─────────────────────────

/// 改卡片的一句话表述。
#[tauri::command]
pub fn learning_update_card_one_line(
    db: Option<String>,
    card_id: String,
    one_line: String,
) -> Result<(), String> {
    learning_edit::update_card_one_line(&resolve_db(db), &card_id, &one_line)
}

/// 设置卡片疑问标记。
#[tauri::command]
pub fn learning_set_card_doubt(
    db: Option<String>,
    card_id: String,
    doubt: bool,
) -> Result<(), String> {
    learning_edit::set_card_doubt(&resolve_db(db), &card_id, doubt)
}

/// 撤下卡片（可恢复）。
#[tauri::command]
pub fn learning_retire_card(
    db: Option<String>,
    card_id: String,
    reason: String,
) -> Result<(), String> {
    learning_edit::retire_card(&resolve_db(db), &card_id, &reason)
}

/// 恢复撤下的卡片。
#[tauri::command]
pub fn learning_restore_card(db: Option<String>, card_id: String) -> Result<bool, String> {
    learning_edit::restore_card(&resolve_db(db), &card_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ariadne_pipeline::db::StateDb;

    /// 命令层是薄适配，可直接调用以覆盖 IPC 的参数形状与往返。
    #[test]
    fn path_entry_commands_round_trip() {
        let dir = std::env::temp_dir().join(format!("ariadne-cmdedit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.db");
        {
            let db = StateDb::open(&path).unwrap();
            db.ensure_domain("Python", "{}").unwrap();
        }
        let db = Some(path.to_string_lossy().to_string());

        let id =
            learning_add_path_entry(db.clone(), None, "pending".into(), None, "补个例子".into())
                .unwrap();
        assert!(learning_resolve_path_entry(db.clone(), id).unwrap());

        // 门槛错误应原样冒到 IPC 边界
        assert!(learning_add_path_entry(db, None, "乱写".into(), None, "x".into()).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
