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

    /// 从 `domain.calibration_json` 反解（**容错**）。
    ///
    /// 老库/手改过的 JSON 都可能缺字段或不是这个形状：解析不出来的字段一律回代填假设，
    /// 不让一份坏 JSON 把回填入口卡死（设置丢了不该让应用起不来，同 settings 的口径）。
    pub fn from_json(text: &str) -> Self {
        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(_) => return Self::placeholder(),
        };
        let pick = |key: &str, default: &str| {
            value
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(default)
                .to_string()
        };
        Self {
            purpose: pick("用途", PLACEHOLDER_PURPOSE),
            level: pick("基础", PLACEHOLDER_LEVEL),
            budget: pick("预算", PLACEHOLDER_BUDGET),
        }
    }

    /// 回填：**只覆盖真正给了值的项**（空串/空白 = 这次不动它）。
    ///
    /// 「用真实值覆盖假设」与「保留还没想好的项」是同一件事的两面：用户常常先答一两项，
    /// 剩下那项不该被顺手写空。
    pub fn merged_with(
        &self,
        purpose: Option<String>,
        level: Option<String>,
        budget: Option<String>,
    ) -> Self {
        let fill = |v: Option<String>, old: &str| {
            v.map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| old.to_string())
        };
        Self {
            purpose: fill(purpose, &self.purpose),
            level: fill(level, &self.level),
            budget: fill(budget, &self.budget),
        }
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

    /// 回填只动给了值的项，剩下的假设原样留着。
    #[test]
    fn backfill_overwrites_only_the_given_fields() {
        let c = Calibration::placeholder().merged_with(
            Some(" 上手写项目 ".into()),
            None,
            Some("".into()),
        );
        assert_eq!(c.purpose, "上手写项目", "首尾空白应清掉");
        assert_eq!(c.level, PLACEHOLDER_LEVEL, "没给的项不该被写空");
        assert_eq!(c.budget, PLACEHOLDER_BUDGET, "空串视同没给");
        assert_eq!(c.pending_fields(), vec!["基础", "预算"]);

        // JSON 来源标注随之变化：不再是整份代填
        let json = c.to_json();
        assert!(json.contains("用户回填"));
        assert!(
            json.contains("基础"),
            "仍为代填的字段要留在 JSON 里便于复验"
        );
    }

    /// 反解要容错：坏 JSON / 缺字段 / 非字符串值都回代填假设，不 panic。
    #[test]
    fn from_json_is_tolerant() {
        assert_eq!(
            Calibration::from_json("{ 这不是 json").is_placeholder(),
            true
        );
        let partial = Calibration::from_json(r#"{"用途":"上手写项目"}"#);
        assert_eq!(partial.purpose, "上手写项目");
        assert_eq!(partial.level, PLACEHOLDER_LEVEL);
        let weird = Calibration::from_json(r#"{"用途":123,"基础":"有基础","预算":" 2 小时 "}"#);
        assert_eq!(weird.purpose, PLACEHOLDER_PURPOSE, "非字符串值回假设");
        assert_eq!(weird.level, "有基础");
        assert_eq!(weird.budget, "2 小时", "值要 trim");
    }

    /// 往返：落库的形状能被自己反解回来（回填的读改写全靠这条）。
    #[test]
    fn json_round_trips_through_from_json() {
        let c =
            Calibration::from_parts(Some("上手写项目".into()), None, Some("每天 2 小时".into()));
        assert_eq!(Calibration::from_json(&c.to_json()), c);
    }
}
