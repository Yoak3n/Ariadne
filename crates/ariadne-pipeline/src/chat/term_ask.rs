//! 术语追问的措辞：点了术语、库里又没卡时，系统替他发的那一轮。
//!
//! 两半分开放，各自可单测：
//! - [`question`]：**可见的用户消息**（会成为支线轮的「你问的」那一行，所以是给人看的人话）；
//! - [`requirement`]：**不可见的本轮要求**，追加在状态摘要末尾——实测「清单写在 system 段的
//!   开头」会被系统性无视，贴着任务消息才稳定生效（同 `chat/section.rs` 的教训）。
//!
//! 要求里点名 `concept` 必须是术语原文：前端「问过没有」的判据就是
//! 「库里有一张 concept 等于术语名的活跃卡」，名字被模型改写（`终端（Terminal）`）
//! 就会判成没问过、白问一遍。
//!
//! 所以这条不变量**不靠提示词自觉**（2026-10-19 实测：模型落卡写成
//! 「终端与 shell 的分工」，复用从此永远扑空）：落库前 [`pin_concept`] 把含术语
//! 原文的卡名钉回原文；整轮连含原文的卡都没有，就由 [`settled`] 判定后喂一轮纠正。

use ariadne_agent::domain::CardRecord;

use crate::db::StateDb;

/// 自动发出去的那句问题（术语原文带引号，缩略词不至于看起来像语法）。
pub fn question(term: &str) -> String {
    format!("「{term}」是什么？讲清它是什么、为什么需要它，再给一个能上手的具体例子。")
}

/// 追加在状态摘要末尾的本轮要求（`concept` 照抄术语原文）。
pub fn requirement(term: &str) -> String {
    format!(
        "\n（本轮是术语追问：用户点了术语「{term}」。讲完调用 write_card 落一张卡——\
         concept 必须就是「{term}」原文（别加括号注解），one_line 一句话，\
         anchor_node 也用「{term}」，source 用「提问沉淀」，reason 用「新概念」。）"
    )
}

/// 把这一轮的卡名钉回术语原文（术语追问轮落库前由编排层调）。
///
/// 判据认的是**恰名**卡，所以：批量里已有恰名卡就都不动（多出的卡是各自独立的
/// 概念）；没有恰名卡则把**第一张** concept 含术语原文的卡改名——追问轮的卡本来
/// 就是为这个术语讲的，名字只是被模型改写了；连含原文的都没有就原样放行，
/// 交给 [`settled`] 判定后的纠正轮。
pub fn pin_concept(cards: &mut [CardRecord], term: &str) {
    if term.is_empty() || cards.iter().any(|c| c.concept == term) {
        return;
    }
    if let Some(card) = cards.iter_mut().find(|c| c.concept.contains(term)) {
        card.concept = term.to_string();
    }
}

/// 术语追问轮末的纠正消息：该术语的恰名活跃卡没落上就给一轮，落上了则 `None`。
///
/// 判据以**库**为准、不看本轮内存——工具层的查重与改名都只是内存面，
/// 唯一说了算的是落库后卡表里有没有那张卡（实测 br_5：整轮讲完、write_card
/// 一次没调，内存里自然什么都没有）。
pub fn correction_if_unsettled(
    db: &StateDb,
    domain_id: &str,
    term: &str,
) -> Result<Option<String>, String> {
    if settled(db, domain_id, term)? {
        return Ok(None);
    }
    Ok(Some(format!(
        "【修正】讲完了但没有为「{term}」落卡。{}",
        requirement(term)
    )))
}

/// 该术语的恰名活跃卡是否已在库里。
pub fn settled(db: &StateDb, domain_id: &str, term: &str) -> Result<bool, String> {
    Ok(db.list_cards(domain_id)?.iter().any(|c| c.concept == term))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 可见那句是人话：带术语原文，不带内部工具名。
    #[test]
    fn question_is_human_readable() {
        let q = question("终端");
        assert!(q.contains("「终端」"), "{q}");
        assert!(!q.contains("write_card"), "内部工具名不进可见的问题：{q}");
        assert!(!q.contains("concept"), "字段名不进可见的问题：{q}");
    }

    /// 要求里钉住工具与卡的口径；`concept` 必须能被「按名字查卡」命中。
    #[test]
    fn requirement_pins_the_card_concept() {
        let r = requirement("终端");
        assert!(r.starts_with('\n'), "追加在摘要末尾，别与上一行粘连");
        assert!(r.contains("write_card"), "{r}");
        assert!(r.contains("「终端」") && r.contains("concept"), "{r}");
        assert!(r.contains("提问沉淀"), "沉淀来源用已有枚举值：{r}");
        assert!(r.contains("新概念"), "落卡理由用已有枚举值：{r}");
    }

    /// 构造一张待落库的卡（只关心 concept，其余字段填口径内默认值）。
    fn card(concept: &str) -> CardRecord {
        CardRecord {
            concept: concept.to_string(),
            one_line: "一句话".to_string(),
            anchor_node: concept.to_string(),
            origin: "提问沉淀".to_string(),
            reason: "新概念".to_string(),
            creator_role: "trunk".to_string(),
            creator_turn: 5,
            creator_branch: Some("br_6".to_string()),
        }
    }

    /// 模型改写卡名（实测「终端与 shell 的分工」）→ 钉回术语原文。
    #[test]
    fn pin_renames_the_rewritten_concept() {
        let mut cards = vec![card("终端与 shell 的分工")];
        pin_concept(&mut cards, "终端");
        assert_eq!(cards[0].concept, "终端");
    }

    /// 批量里已有恰名卡就都不动：其余卡是各自独立的概念，不该被并进来。
    #[test]
    fn pin_keeps_batch_that_already_has_the_exact_card() {
        let mut cards = vec![card("终端"), card("终端与 shell 的分工")];
        pin_concept(&mut cards, "终端");
        assert_eq!(cards[0].concept, "终端");
        assert_eq!(cards[1].concept, "终端与 shell 的分工");
    }

    /// 多张含原文的卡只钉第一张；落库的唯一约束会拦住改剩下的重名。
    #[test]
    fn pin_touches_only_the_first_match() {
        let mut cards = vec![card("终端与 shell 的分工"), card("终端的历史")];
        pin_concept(&mut cards, "终端");
        assert_eq!(cards[0].concept, "终端");
        assert_eq!(cards[1].concept, "终端的历史");
    }

    /// 整轮没落卡（br_5 的实测失败）→ 原样放行，交给纠正轮。
    #[test]
    fn pin_leaves_batch_without_any_match() {
        let mut cards = vec![card("shell"), card("命令提示符")];
        pin_concept(&mut cards, "终端");
        assert_eq!(cards[0].concept, "shell");
        assert_eq!(cards[1].concept, "命令提示符");
    }

    /// 空术语不匹配任何东西（`contains("")` 恒真，须挡住）。
    #[test]
    fn pin_ignores_empty_term() {
        let mut cards = vec![card("shell")];
        pin_concept(&mut cards, "");
        assert_eq!(cards[0].concept, "shell");
    }
}
