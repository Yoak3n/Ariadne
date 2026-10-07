//! 判定契约与工具层门槛（纯逻辑，可单测）。

use std::collections::HashSet;

/// 判定档位词表（工具层门槛；写别的即拒）。
pub const VERDICTS: [&str; 3] = ["讲清了", "差一点", "没讲清"];

/// 缺的一块：清单里的哪个部件没讲到。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MissingItem {
    /// 节点原名（必须在本次检查的邻域里）。
    pub node: String,
    /// 缺什么（一句话）。
    pub why: String,
}

/// 讲错的一处。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WrongItem {
    /// 错在哪。
    pub point: String,
    /// 怎么改（可执行）。
    pub fix: String,
}

/// 一次费曼检查的判定。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Verdict {
    /// 判定档位（[`VERDICTS`] 之一）。
    pub verdict: String,
    /// 讲到了的部件 / 前置（节点原名）。
    #[serde(default)]
    pub covered: Vec<String>,
    /// 没讲到的部件 / 前置。
    #[serde(default)]
    pub missing: Vec<MissingItem>,
    /// 讲错的地方。
    #[serde(default)]
    pub wrong: Vec<WrongItem>,
    /// 下一步建议（一句话，可省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice: Option<String>,
}

impl Verdict {
    /// 是否讲清了——唯一会推进节点生命周期的档位。
    pub fn passed(&self) -> bool {
        self.verdict == VERDICTS[0]
    }

    /// 缺 + 错的总数（0 = 这次没挑出问题）。
    pub fn issue_count(&self) -> usize {
        self.missing.len() + self.wrong.len()
    }
}

/// 工具层门槛：`known` = 本次邻域里的节点原名集合。
///
/// 返回 `Err` 即拒收（模型可以改了重交）。
pub fn validate(verdict: &Verdict, known: &HashSet<String>) -> Result<(), String> {
    if !VERDICTS.contains(&verdict.verdict.as_str()) {
        return Err(format!(
            "判定必须是 {VERDICTS:?} 之一，收到: {}",
            verdict.verdict
        ));
    }
    // 「差一点 / 没讲清」却一条缺/错都不写 = 自相矛盾的判定：用户拿不到任何可行动的东西。
    // 这不是「没写可选字段」（那种一律放行），而是「写了但写错」。
    if verdict.verdict != VERDICTS[0] && verdict.issue_count() == 0 {
        return Err(format!(
            "判定是「{}」却没写缺哪块 / 错在哪——从清单里挑出 missing，或指出 wrong；\
             指不出来就把判定改成「{}」",
            verdict.verdict, VERDICTS[0]
        ));
    }
    for label in &verdict.covered {
        if !known.contains(label) {
            return Err(format!(
                "讲到的「{label}」不在本次检查的邻域里——请照抄邻域里的节点原名"
            ));
        }
    }
    for item in &verdict.missing {
        if !known.contains(&item.node) {
            return Err(format!(
                "缺的「{}」不在本次检查的邻域里——请照抄邻域里的节点原名",
                item.node
            ));
        }
        if item.why.trim().is_empty() {
            return Err(format!("缺的「{}」要写一句缺什么（why 不能空）", item.node));
        }
    }
    for item in &verdict.wrong {
        if item.point.trim().is_empty() || item.fix.trim().is_empty() {
            return Err("讲错的一处要同时写清「错在哪」与「怎么改」".to_string());
        }
    }
    Ok(())
}
