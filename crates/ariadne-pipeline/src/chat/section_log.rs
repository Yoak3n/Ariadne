//! 课表台账：会话轮号 → 教学节点（画布按章画分隔线用）。
//!
//! 会话日志由 cos 写、事件形状是外部契约，不往里塞自定义字段；这份台账是本进程侧
//! 的小投影：**这一轮教学课落在图的哪个节点**。放在 `chat-<slug>/sections.jsonl`，
//! 与会话同目录；旧会话没有它 = 没有分隔线，不算错。
//!
//! 只记主干教学轮；支线轮（提问/答题）没有章归属。重试会追加同号记录，
//! 读侧按轮号去重（后写胜出）。

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 台账文件名（与会话同目录）。
pub const SECTIONS_FILE: &str = "sections.jsonl";

/// 一条记录：第 `turn` 轮讲的是 `node_id` 这一节。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnSection {
    /// 会话内全局轮号（与 `ChatTurn.turn` 同源）。
    pub turn: u32,
    /// 教学节点行 id（图谱 `node.id`）。
    pub node_id: String,
}

/// 台账路径。
pub fn path(dir: &Path) -> PathBuf {
    dir.join(SECTIONS_FILE)
}

/// 追加一条记录。目录不存在就建；失败由调用方决定是否吞掉（显示件，不拖垮教学）。
pub fn record(dir: &Path, turn: u32, node_id: &str) -> Result<(), String> {
    let record = TurnSection {
        turn,
        node_id: node_id.to_string(),
    };
    let line = serde_json::to_string(&record).map_err(|e| format!("序列化课表台账失败: {e}"))?;
    fs::create_dir_all(dir).map_err(|e| format!("创建会话目录 {} 失败: {e}", dir.display()))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(dir))
        .map_err(|e| format!("打开课表台账失败: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("写课表台账失败: {e}"))
}

/// 读出全部记录（按轮号升序；同一轮号后写胜出）。
///
/// 文件不存在 = 空；坏行跳过——台账是显示件，不该因为一行坏 JSON 挡住会话树。
pub fn load(dir: &Path) -> Result<Vec<TurnSection>, String> {
    let path = path(dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("读课表台账失败: {e}"))?;
    let mut by_turn: HashMap<u32, TurnSection> = HashMap::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Ok(record) = serde_json::from_str::<TurnSection>(line) {
            by_turn.insert(record.turn, record);
        }
    }
    let mut out: Vec<TurnSection> = by_turn.into_values().collect();
    out.sort_by_key(|record| record.turn);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ariadne-sections-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_loads_as_empty() {
        let dir = temp_dir("missing");
        assert_eq!(load(&dir).unwrap(), Vec::new());
    }

    #[test]
    fn roundtrip_keeps_turn_order() {
        let dir = temp_dir("roundtrip");
        record(&dir, 3, "nod_c").unwrap();
        record(&dir, 1, "nod_a").unwrap();
        record(&dir, 2, "nod_b").unwrap();
        assert_eq!(
            load(&dir).unwrap(),
            vec![
                TurnSection {
                    turn: 1,
                    node_id: "nod_a".into()
                },
                TurnSection {
                    turn: 2,
                    node_id: "nod_b".into()
                },
                TurnSection {
                    turn: 3,
                    node_id: "nod_c".into()
                },
            ]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn retry_same_turn_keeps_the_last_record() {
        let dir = temp_dir("retry");
        record(&dir, 1, "nod_a").unwrap();
        record(&dir, 1, "nod_b").unwrap();
        assert_eq!(load(&dir).unwrap()[0].node_id, "nod_b");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let dir = temp_dir("corrupt");
        record(&dir, 1, "nod_a").unwrap();
        let mut file = OpenOptions::new().append(true).open(path(&dir)).unwrap();
        writeln!(file, "这不是 JSON").unwrap();
        assert_eq!(load(&dir).unwrap().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
}
