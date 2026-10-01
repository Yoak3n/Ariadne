//! 校准三参数（学习用途 / 已有基础 / 时间预算）。
//!
//! 口径（用户定稿）：校准**只决定深浅与先后次序，不砍分支**；
//! 三参数是管线的真实输入——CLI 参数 > 代填假设（显式标注来源，便于回填复验）。

use serde::Deserialize;

/// 代填假设：学习用途。
pub const PLACEHOLDER_PURPOSE: &str = "系统入门全景并能上手";
/// 代填假设：已有基础。
pub const PLACEHOLDER_LEVEL: &str = "零基础";
/// 代填假设：时间预算。
pub const PLACEHOLDER_BUDGET: &str = "每天 1 小时 × 4 周";

/// 校准三参数（三行汇总口径与 `prompts/s2-calibrate.md` 一致）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Calibration {
    /// 学习用途：决定图剪裁。
    pub purpose: String,
    /// 已有基础：决定术语表初值。
    pub level: String,
    /// 时间预算：决定第一条路径长度。
    pub budget: String,
}

impl Default for Calibration {
    fn default() -> Self {
        Self::placeholder()
    }
}

impl Calibration {
    /// 全代填假设（用户未回填时使用）。
    pub fn placeholder() -> Self {
        Self {
            purpose: PLACEHOLDER_PURPOSE.to_string(),
            level: PLACEHOLDER_LEVEL.to_string(),
            budget: PLACEHOLDER_BUDGET.to_string(),
        }
    }

    /// 由分项参数构造；缺省项落代填假设（空串视同缺省）。
    pub fn from_parts(
        purpose: Option<String>,
        level: Option<String>,
        budget: Option<String>,
    ) -> Self {
        let pick = |v: Option<String>, d: &str| {
            v.filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| d.to_string())
        };
        Self {
            purpose: pick(purpose, PLACEHOLDER_PURPOSE),
            level: pick(level, PLACEHOLDER_LEVEL),
            budget: pick(budget, PLACEHOLDER_BUDGET),
        }
    }

    /// 是否三项都仍是代填假设。
    pub fn is_placeholder(&self) -> bool {
        self.purpose == PLACEHOLDER_PURPOSE
            && self.level == PLACEHOLDER_LEVEL
            && self.budget == PLACEHOLDER_BUDGET
    }

    /// 仍是代填假设的字段名（回填提醒用；空 = 已全部回填）。
    pub fn pending_fields(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.purpose == PLACEHOLDER_PURPOSE {
            v.push("用途");
        }
        if self.level == PLACEHOLDER_LEVEL {
            v.push("基础");
        }
        if self.budget == PLACEHOLDER_BUDGET {
            v.push("预算");
        }
        v
    }

    /// 落 `domain.calibration_json`（带来源标注，回填复验时可区分假设与真实值）。
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "用途": self.purpose,
            "基础": self.level,
            "预算": self.budget,
            "来源": if self.is_placeholder() { "代填假设（待回填）" } else { "用户回填" },
            "仍为代填的字段": self.pending_fields(),
        })
        .to_string()
    }

    /// 一行汇总：`用途=…；基础=…；预算=…`。
    pub fn to_line(&self) -> String {
        format!(
            "用途={}；基础={}；预算={}",
            self.purpose, self.level, self.budget
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_is_flagged_and_reports_pending_fields() {
        let c = Calibration::placeholder();
        assert!(c.is_placeholder());
        assert_eq!(c.pending_fields(), vec!["用途", "基础", "预算"]);
        assert!(c.to_json().contains("代填假设"));
    }

    #[test]
    fn partial_input_fills_only_given_fields() {
        let c = Calibration::from_parts(Some("上手写项目".into()), None, Some("  ".into()));
        assert_eq!(c.purpose, "上手写项目");
        assert_eq!(c.level, PLACEHOLDER_LEVEL);
        assert_eq!(c.budget, PLACEHOLDER_BUDGET);
        assert!(!c.is_placeholder());
        assert_eq!(c.pending_fields(), vec!["基础", "预算"]);
    }
}
