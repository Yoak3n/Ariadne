//! 费曼判定的契约与工具层门槛（纯逻辑，可单测）。
//!
//! 门槛分层原则与图谱校验器同一条：**只拒「写了但写错」，不拒「没写」**。
//! 空数组一律放行；只有下列情况才拒——判定词表外的档位、引用了邻域之外的节点、
//! 写了条目却把说明留空。这样新增可选字段不会把已经跑通的检查卡死。

use std::collections::HashSet;
use std::sync::Mutex;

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

/// 本轮判定的仓储：工具写入，编排层读。
///
/// 一轮只收一次（第二次提交被拒）；被拒的尝试也留痕——和落卡门槛同一条道理，
/// 事后要能分清「没提交」与「提交被拦」。
#[derive(Default)]
pub struct VerdictStore {
    /// 已收到的判定。
    slot: Mutex<Option<Verdict>>,
    /// 被拒尝试的留痕（`CODE: 明细`）。
    rejections: Mutex<Vec<String>>,
}

impl VerdictStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 收下判定；本轮已收过则返回 `false`。
    pub fn submit(&self, verdict: Verdict) -> bool {
        let mut slot = self.slot.lock().unwrap();
        if slot.is_some() {
            return false;
        }
        *slot = Some(verdict);
        true
    }

    /// 记录一次拒收（审计）。
    pub fn record_rejection(&self, code: &str, detail: &str) {
        self.rejections
            .lock()
            .unwrap()
            .push(format!("{code}: {detail}"));
    }

    /// 被拒尝试（落行为信号用）。
    pub fn rejections(&self) -> Vec<String> {
        self.rejections.lock().unwrap().clone()
    }

    /// 取出本轮判定（`None` = 模型压根没调工具）。
    pub fn take(&self) -> Option<Verdict> {
        self.slot.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> HashSet<String> {
        ["参数与返回值", "作用域", "变量与类型"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    fn verdict(missing: Vec<MissingItem>, wrong: Vec<WrongItem>) -> Verdict {
        Verdict {
            verdict: "差一点".into(),
            covered: vec!["参数与返回值".into()],
            missing,
            wrong,
            advice: None,
        }
    }

    #[test]
    fn empty_lists_pass_the_gate() {
        // 只拒「写了但写错」：没写的一律放行
        let v = Verdict {
            verdict: "讲清了".into(),
            covered: vec![],
            missing: vec![],
            wrong: vec![],
            advice: None,
        };
        assert_eq!(validate(&v, &known()), Ok(()));
        assert!(v.passed());
        assert_eq!(v.issue_count(), 0);
    }

    #[test]
    fn rejects_verdict_word_outside_the_vocabulary() {
        let mut v = verdict(vec![], vec![]);
        v.verdict = "还行吧".into();
        let err = validate(&v, &known()).unwrap_err();
        assert!(err.contains("判定必须是"), "{err}");
    }

    #[test]
    fn rejects_a_verdict_that_contradicts_its_own_empty_lists() {
        // 差一点却一条缺/错都不写：用户拿不到可行动的东西
        let v = verdict(vec![], vec![]);
        let err = validate(&v, &known()).unwrap_err();
        assert!(err.contains("却没写缺哪块"), "{err}");
        // 讲清了则不要求写缺/错
        let passed = Verdict {
            verdict: "讲清了".into(),
            ..verdict(vec![], vec![])
        };
        assert_eq!(validate(&passed, &known()), Ok(()));
    }

    #[test]
    fn rejects_references_outside_the_neighborhood() {
        let mut v = verdict(
            vec![MissingItem {
                node: "作用域".into(),
                why: "没提".into(),
            }],
            vec![],
        );
        v.covered = vec!["闭包".into()];
        assert!(validate(&v, &known()).unwrap_err().contains("不在本次检查的邻域里"));

        let v = verdict(
            vec![MissingItem {
                node: "闭包".into(),
                why: "没提".into(),
            }],
            vec![],
        );
        assert!(validate(&v, &known()).unwrap_err().contains("不在本次检查的邻域里"));
    }

    #[test]
    fn rejects_written_but_empty_explanations() {
        let v = verdict(
            vec![MissingItem {
                node: "作用域".into(),
                why: "   ".into(),
            }],
            vec![],
        );
        assert!(validate(&v, &known()).unwrap_err().contains("why 不能空"));

        let v = verdict(
            vec![],
            vec![WrongItem {
                point: "说作用域是全局的".into(),
                fix: "".into(),
            }],
        );
        assert!(validate(&v, &known()).unwrap_err().contains("怎么改"));
    }

    #[test]
    fn store_takes_only_the_first_submission_and_keeps_rejections() {
        let store = VerdictStore::new();
        assert!(store.submit(verdict(vec![], vec![])));
        assert!(!store.submit(verdict(vec![], vec![])), "第二轮提交应被拒");
        store.record_rejection("GATE_JOIN", "已提交过");
        assert_eq!(store.rejections().len(), 1);
        assert_eq!(store.take().unwrap().verdict, "差一点");
    }
}
