//! 一次费曼检查的落盘记录（事实源的一行）。

use std::io::Write;
use std::path::Path;

use ariadne_agent::domain::{MissingItem, WrongItem};

/// 事实源格式版本（**每条记录都带**，不是单独的头行）。
///
/// 为什么不放头行：这是 append-only 日志，头行会让「行号 = `event_seq`」的语义整体错位，
/// 而且文件被截断时头行可能不在。逐条带版本对追加式日志更稳。
/// 老记录没有这个字段，反序列化按 0（未标版本）处理。
pub const CHECK_LOG_VERSION: u32 = 1;

/// 检查记录：一次检查一行 JSON（`runs/check-<领域>.jsonl`）。
///
/// 字段就是判定本身的形状 + 「谁在什么领域讲了哪个概念」——判定是模型给的结构化结论，
/// 不是正文；正文（`reply`）不进事实源，它只是这一次的呈现。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckLog {
    /// 记录格式版本（见 [`CHECK_LOG_VERSION`]）。
    #[serde(default)]
    pub v: u32,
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
pub(super) fn append(path: &Path, entry: &CheckLog) -> Result<String, String> {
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
pub(super) fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// 读回整份事实源（按写入顺序，旧 → 新）。文件不存在 = 空历史，不算错。
///
/// 版本比本程序支持的新就直接报错——**不猜字段**：宁可让人看到「该升级了」，
/// 也不要把新格式的语义悄悄读错，那会让 `event_seq` 指向错误的记录。
pub fn read_all(path: &Path) -> Result<Vec<CheckLog>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("读检查事实源 {} 失败: {e}", path.display())),
    };
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let entry: CheckLog = serde_json::from_str(line)
            .map_err(|e| format!("检查事实源 {} 第 {} 行解析失败: {e}", path.display(), i + 1))?;
        if entry.v > CHECK_LOG_VERSION {
            return Err(format!(
                "检查事实源 {} 第 {} 行版本 {} 高于本程序支持的 {}，请升级后再读",
                path.display(),
                i + 1,
                entry.v,
                CHECK_LOG_VERSION
            ));
        }
        out.push(entry);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(node: &str) -> CheckLog {
        CheckLog {
            v: CHECK_LOG_VERSION,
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
        assert_eq!(first.v, CHECK_LOG_VERSION, "新写的记录必须带版本");

        // 读回来：顺序不变、条数一致
        let back = read_all(&path).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].node, "函数");
        assert_eq!(back[1].node, "作用域");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 老记录（没有 `v` 字段）必须能读——版本是**加**上去的，不是替换格式。
    #[test]
    fn legacy_records_without_version_still_read() {
        let dir =
            std::env::temp_dir().join(format!("ariadne-checklog-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("check-Python.jsonl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            r#"{"domain":"Python","node":"函数","node_id":"n_1","explanation":"x","verdict":"差一点","covered":[],"missing":[],"wrong":[],"advice":null,"created_at":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();

        let back = read_all(&path).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].v, 0, "缺版本字段按 0 = 未标版本处理");
        assert_eq!(back[0].node, "函数");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 版本比本程序新时必须报错，不能按旧字段猜着读。
    #[test]
    fn newer_records_are_refused_instead_of_misread() {
        let dir = std::env::temp_dir().join(format!("ariadne-checklog-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("check-Python.jsonl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            r#"{"v":9999,"domain":"Python","node":"函数","node_id":"n_1","explanation":"x","verdict":"差一点","covered":[],"missing":[],"wrong":[],"advice":null,"created_at":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();

        let err = read_all(&path).unwrap_err();
        assert!(err.contains("9999"), "报错要说清版本：{err}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 文件不存在 = 空历史（第一次检查之前就是这个状态）。
    #[test]
    fn missing_file_reads_as_empty_history() {
        let path = std::env::temp_dir().join("ariadne-checklog-does-not-exist.jsonl");
        let _ = std::fs::remove_file(&path);
        assert!(read_all(&path).unwrap().is_empty());
    }
}
