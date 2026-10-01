//! 卡片依据等级回填：节点已挂来源的最高档 > 节点依据等级映射。
//!
//! 原实现把 `card.source_grade` 恒写「推断」，与「幻觉可见」原则相悖——
//! 卡片明明挂在有锚定来源的节点上却标推断，读者无法据以判断可信度。

use rusqlite::{params, OptionalExtension};

use super::StateDb;

/// 来源等级优先级（高 → 低，与 schema `source.grade` 词表一致）。
pub const SOURCE_PRIORITY: [&str; 3] = ["锚定", "目录级", "参考"];

/// 无锚点或无法判定时的兜底等级。
pub const UNKNOWN: &str = "推断";

/// 由节点依据等级映射卡片等级（节点没挂来源时的兜底）。
pub fn grade_from_evidence(evidence_grade: &str) -> &'static str {
    match evidence_grade {
        "锚定依据" => "锚定",
        "仅联网源" => "参考",
        _ => UNKNOWN,
    }
}

/// 从一组来源等级里取最高档；空则 None。
pub fn best_source_grade(grades: &[String]) -> Option<&'static str> {
    SOURCE_PRIORITY
        .iter()
        .copied()
        .find(|top| grades.iter().any(|g| g == top))
}

impl StateDb {
    /// 解析锚点节点的卡片依据等级：优先节点已挂来源的最高档，其次按依据等级映射。
    pub(super) fn card_grade_for_node(&self, node_row_id: &str) -> Result<String, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT s.grade FROM node_source ns
                 JOIN source s ON s.id = ns.source_id
                 WHERE ns.node_id = ?1",
            )
            .map_err(|e| format!("准备来源等级查询失败: {e}"))?;
        let rows = stmt
            .query_map(params![node_row_id], |r| r.get::<_, String>(0))
            .map_err(|e| format!("来源等级查询失败: {e}"))?;
        let grades: Vec<String> = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("来源等级读取失败: {e}"))?;
        if let Some(best) = best_source_grade(&grades) {
            return Ok(best.to_string());
        }

        let evidence: Option<String> = self
            .conn
            .query_row(
                "SELECT evidence_grade FROM node WHERE id = ?1",
                params![node_row_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("节点依据等级查询失败: {e}"))?;
        Ok(evidence
            .map(|e| grade_from_evidence(&e).to_string())
            .unwrap_or_else(|| UNKNOWN.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_maps_to_card_grade() {
        assert_eq!(grade_from_evidence("锚定依据"), "锚定");
        assert_eq!(grade_from_evidence("仅联网源"), "参考");
        assert_eq!(grade_from_evidence("属推断待验"), "推断");
        // 词表外的值一律兜底为推断，不猜
        assert_eq!(grade_from_evidence("莫名其妙"), "推断");
    }

    #[test]
    fn best_source_grade_picks_highest() {
        assert_eq!(best_source_grade(&[]), None);
        assert_eq!(
            best_source_grade(&["参考".into(), "目录级".into()]),
            Some("目录级")
        );
        assert_eq!(
            best_source_grade(&["参考".into(), "锚定".into(), "目录级".into()]),
            Some("锚定")
        );
    }
}
