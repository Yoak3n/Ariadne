//! 一次费曼检查的落盘记录（事实源的一行）。

use std::io::Write;
use std::path::Path;

use ariadne_agent::domain::{MissingItem, WrongItem};

/// 检查记录：一次检查一行 JSON（`runs/check-<领域>.jsonl`）。
///
/// 字段就是判定本身的形状 + 「谁在什么领域讲了哪个概念」——判定是模型给的结构化结论，
/// 不是正文；正文（`reply`）不进事实源，它只是这一次的呈现。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckLog {
    /// 领域名。
    pub domain: String,
    /// 目标概念名。
    pub node: String,
    /// 目标节点行 id。
    pub node_id: String,
    /// 用户用自己的话讲的那一段（原文，未截断）。
    pub explanation: String,
    /// 判定档位（没提交工具时是 `未提交`）。
    pub verdict: String,
    /// 讲到了的部件 / 前置。
    pub covered: Vec<String>,
    /// 没讲到的。
    pub missing: Vec<MissingItem>,
    /// 讲错的。
    pub wrong: Vec<WrongItem>,
    /// 一句建议。
    pub advice: Option<String>,
    /// 记录时间（ISO-8601 UTC）。
    pub created_at: String,
}

/// 追加一条记录；返回**写入后的行号**（1 起，就是 `behavior_signal.event_seq` 指的值）。
///
/// 为什么不用 cos 的会话日志：费曼检查**每次自足**，拿会话当事实源会把上一次的讲解
/// 一起喂进下一次；而 cos 的 `save_jsonl` 是覆盖式重写，也留不住历史。
/// 这里就是最朴素的逐行追加——append-only 是这一层的全部要求。
pub fn append(path: &Path, entry: &CheckLog) -> Result<String, String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建检查日志目录 {} 失败: {e}", parent.display()))?;
    }
    let seq = std::fs::read_to_string(path)
        .map(|text| text.lines().count())
        .unwrap_or(0)
        + 1;

    let mut line = serde_json::to_string(entry).map_err(|e| format!("序列化检查记录失败: {e}"))?;
    line.push('\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("打开检查日志 {} 失败: {e}", path.display()))?;
    file.write_all(line.as_bytes())
        .map_err(|e| format!("写检查日志 {} 失败: {e}", path.display()))?;
    Ok(seq.to_string())
}

/// ISO-8601 UTC 秒级时间戳（与 schema 的时间戳约定一致）。
pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(node: &str) -> CheckLog {
        CheckLog {
            domain: "Python".into(),
            node: node.into(),
            node_id: format!("n_{node}"),
            explanation: "我的理解是……".into(),
            verdict: "差一点".into(),
            covered: vec!["参数与返回值".into()],
            missing: vec![MissingItem {
                node: "作用域".into(),
                why: "没提局部与全局".into(),
            }],
            wrong: vec![],
            advice: None,
            created_at: now_iso(),
        }
    }

    #[test]
    fn appends_one_line_per_check_and_counts_lines_as_seq() {
        let dir = std::env::temp_dir().join(format!("ariadne-checklog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("check-Python.jsonl");

        assert_eq!(append(&path, &entry("函数")).unwrap(), "1");
        assert_eq!(append(&path, &entry("作用域")).unwrap(), "2");

        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        // 每行都是可独立解析的记录（判定的形状原样留底）
        let first: CheckLog = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first.node, "函数");
        assert_eq!(first.missing[0].node, "作用域");
        assert_eq!(first.explanation, "我的理解是……");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
