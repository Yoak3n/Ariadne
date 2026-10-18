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
}
