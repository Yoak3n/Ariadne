//! 评测集（是数据不是代码）：TOML 迷你集的解析与校验。

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;

/// 题目类型：真实 query / 自建留出题（网上查不到，防检索污染）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryKind {
    /// 真实学习意图。
    #[default]
    Real,
    /// 自建留出题（组合式 / 个人化场景；公开材料查不到）。
    Holdout,
}

/// 一条评测题。
#[derive(Debug, Clone, Deserialize)]
pub struct EvalQuery {
    /// 题 id（唯一；报告与产物目录用）。
    pub id: String,
    /// 领域名（喂给管线）。
    pub domain: String,
    /// 学习意图（评测题自带的一句话意图）。
    pub query: String,
    /// 题目类型。
    #[serde(default)]
    pub kind: QueryKind,
    /// 备注（为什么这么出题）。
    #[serde(default)]
    pub notes: Option<String>,
}

/// 一份评测集。
#[derive(Debug, Clone, Deserialize)]
pub struct QuerySet {
    /// 集合名（报告头用）。
    pub name: String,
    /// 题目列表（数组序 = 跑序）。
    pub query: Vec<EvalQuery>,
}

/// 内置迷你集（`eval/mini.toml`）。
pub(super) fn builtin() -> Result<QuerySet, String> {
    parse(include_str!("../../eval/mini.toml"))
}

/// 从文件读评测集。
pub(super) fn load_set(path: &Path) -> Result<QuerySet, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("评测集读不动（{}）: {e}", path.display()))?;
    parse(&text)
}

fn parse(text: &str) -> Result<QuerySet, String> {
    let set: QuerySet = toml::from_str(text).map_err(|e| format!("评测集解析失败: {e}"))?;
    validate(&set)?;
    Ok(set)
}

/// 校验：id 唯一非空、域/题面非空、**至少各一条 real 与 holdout**（防检索污染的纪律要有落点）。
fn validate(set: &QuerySet) -> Result<(), String> {
    if set.query.is_empty() {
        return Err("评测集为空".to_string());
    }
    let mut real = 0usize;
    let mut holdout = 0usize;
    let mut ids = HashSet::new();
    for query in &set.query {
        if query.id.trim().is_empty() {
            return Err("存在空 id 的题目".to_string());
        }
        if !ids.insert(query.id.as_str()) {
            return Err(format!("题 id 重复：{}", query.id));
        }
        if query.domain.trim().is_empty() || query.query.trim().is_empty() {
            return Err(format!("题 {} 的 domain/query 不能为空", query.id));
        }
        match query.kind {
            QueryKind::Real => real += 1,
            QueryKind::Holdout => holdout += 1,
        }
    }
    if real == 0 || holdout == 0 {
        return Err(format!(
            "评测集至少各要一条 real 与 holdout（当前 real {real} / holdout {holdout}）"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 内置迷你集可解析且规模符合口径（~20 条、含留出题）。
    #[test]
    fn builtin_mini_set_is_valid() {
        let set = builtin().expect("内置迷你集应能解析");
        assert!(
            set.query.len() >= 16,
            "迷你集应有 ~20 条（当前 {}）",
            set.query.len()
        );
        let holdouts = set
            .query
            .iter()
            .filter(|q| q.kind == QueryKind::Holdout)
            .count();
        assert!(holdouts >= 3, "留出题应成组（当前 {holdouts}）");
        let ids: std::collections::HashSet<&str> =
            set.query.iter().map(|q| q.id.as_str()).collect();
        assert_eq!(ids.len(), set.query.len(), "id 应唯一");
    }

    /// 缺留出题 / 重复 id 都会被校验拦下。
    #[test]
    fn validation_rejects_missing_holdout_and_duplicates() {
        let no_holdout = r#"
name = "t"
[[query]]
id = "a"
domain = "d"
query = "q"
kind = "real"
"#;
        let error = parse(no_holdout).unwrap_err();
        assert!(error.contains("holdout"), "{error}");

        let dup = r#"
name = "t"
[[query]]
id = "a"
domain = "d"
query = "q"
[[query]]
id = "a"
domain = "d"
query = "q2"
kind = "holdout"
"#;
        let error = parse(dup).unwrap_err();
        assert!(error.contains("重复"), "{error}");
    }
}
