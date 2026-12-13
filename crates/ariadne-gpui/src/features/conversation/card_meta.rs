//! 轮卡的**内容口径**：失败判定、结束标签、过程行、换节阶段文案、支线名。
//!
//! 说法沿用原 web 版（已随 Tauri 桌面端删除）：结束标签、过程行、阶段文案、支线命名。
//! 纯函数，不碰 gpui，放这里是为了能被 `cargo test` 直接钉住。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode, TRUNK_ID};
use ariadne_pipeline::run::SectionPhase;

/// 限长摘要：超出的截成「…」结尾，避免画布/卡片排版吃长文本。
pub fn snippet(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max).collect::<String>())
}

/// 轮耗时人读化（毫秒 → 秒 / 分秒 / 时分秒）。
pub fn duration_text(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        return format!("{secs}秒");
    }
    let mins = secs / 60;
    let rest = secs % 60;
    if mins < 60 {
        return format!("{mins}分{rest}秒");
    }
    format!("{}时{}分", mins / 60, mins % 60)
}

/// 按轮 id 找节点（树重载后刷新右栏用）。
pub fn find_turn<'a>(node: &'a SessionNode, id: &str) -> Option<&'a SessionNode> {
    if node.kind == NodeKind::Turn && node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_turn(child, id))
}

/// 树序里的**最后一条主干轮**（「重试本节」只给这一张卡）。
///
/// 逆序递归：投影里轮与挂在它身上的子支线是先后入列的，所以第一个命中的
/// trunk 轮就是最新的那条。
pub fn last_trunk_turn(node: &SessionNode) -> Option<&SessionNode> {
    if node.kind == NodeKind::Turn && node.branch == TRUNK_ID {
        return Some(node);
    }
    node.children.iter().rev().find_map(last_trunk_turn)
}

/// 一轮是否算失败：没正常完成，或完成了却没有一个字正文。
///
/// 与后端 [`ariadne_pipeline::chat::session::last_trunk_turn_failed`] 同口径；
/// 前端只用它决定按钮出不出现，真正的放行/拒绝在后端。
pub fn turn_failed(node: &SessionNode) -> bool {
    match node.end.as_deref() {
        None => true,
        Some("completed") => node.reply.as_deref().unwrap_or("").trim().is_empty(),
        Some(_) => true,
    }
}

/// 结束原因 → 中文标签；正常完成不显示（卡不需要一个标签证明自己完成了）。
pub fn end_tag(node: &SessionNode) -> Option<String> {
    Some(match node.end.as_deref() {
        Some("completed") => return None,
        None => "没跑完".into(),
        Some("aborted") => "被中断".into(),
        Some("error") => "出错".into(),
        Some("max-tokens") => "触顶".into(),
        Some("blocked") => "被阻塞".into(),
        Some("interrupted") => "已中断".into(),
        Some(other) => other.to_string(),
    })
}

/// 过程入口行：「2分0秒 · 7 步 · 24 次工具」。
///
/// 卡片上只放这一行，明细在右侧抽屉里折着；没有可折的步（纯文字轮）就不显示
/// ——没有明细可点，这一行只会占地方。
pub fn step_hint(node: &SessionNode) -> Option<String> {
    if node.steps.is_empty() {
        return None;
    }
    let tools: usize = node.steps.iter().map(|step| step.calls.len()).sum();
    let mut parts = Vec::new();
    if let Some(ms) = node.duration_ms {
        parts.push(duration_text(ms));
    }
    parts.push(format!("{} 步", node.steps.len()));
    if tools > 0 {
        parts.push(format!("{tools} 次工具"));
    }
    Some(parts.join(" · "))
}

/// 换节阶段的一句话（卡片状态行与进度条共用），与 web `phaseText` 同口径。
pub fn phase_text(phase: Option<&SectionPhase>) -> String {
    match phase {
        None => "正在准备本节".into(),
        Some(SectionPhase::Generate) => "正在生成".into(),
        Some(SectionPhase::Converge { level, total, .. }) => {
            format!("收束摘要 · 第 {level}/{total} 层")
        }
    }
}

/// 这一层在收什么（干级与支线分开说），与 web `phaseTarget` 同口径。
pub fn phase_target(phase: &SectionPhase) -> Option<String> {
    match phase {
        SectionPhase::Generate => None,
        SectionPhase::Converge { trunk, label, .. } => Some(if *trunk {
            "主干（最后一级）".into()
        } else {
            format!("支线「{label}」")
        }),
    }
}

/// 支线编号（`br_12` → 12）。布局会随新卡自动重排，编号是画布上唯一稳定的身份；
/// 编号来自开支线时的顺序，与支线当前落在哪一列无关。
pub fn branch_number(branch_id: &str) -> Option<u32> {
    branch_id.strip_prefix("br_")?.parse().ok()
}

/// 支线的可读名：**内容说话**——取它第一轮里用户那句的开头；
/// 没有轮就退回开支线时记的标签；再没有就叫「新支线」。
pub fn branch_label(branch: &SessionNode) -> String {
    let first_user = branch
        .children
        .iter()
        .find(|child| child.kind == NodeKind::Turn)
        .and_then(|turn| turn.user.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty());
    if let Some(text) = first_user {
        return snippet(text, 12);
    }
    let label = branch.label.trim();
    if !label.is_empty() {
        return label.to_string();
    }
    "新支线".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(id: &str, branch: &str) -> SessionNode {
        SessionNode {
            kind: NodeKind::Turn,
            id: id.into(),
            branch: branch.into(),
            label: String::new(),
            fork_seq: 0,
            closed: None,
            resumed: false,
            turn: Some(1),
            seq_start: None,
            seq_end: Some(1),
            duration_ms: None,
            user: Some("问一句".into()),
            reply: Some("答一句".into()),
            end: Some("completed".into()),
            end_detail: None,
            steps: Vec::new(),
            children: Vec::new(),
        }
    }

    fn branch(id: &str, label: &str, children: Vec<SessionNode>) -> SessionNode {
        let mut node = turn(id, id);
        node.kind = NodeKind::Branch;
        node.label = label.into();
        node.turn = None;
        node.user = None;
        node.reply = None;
        node.end = None;
        node.children = children;
        node
    }

    /// 最新主干轮 = 树序最后一条 trunk 轮（支线轮不算）。
    #[test]
    fn last_trunk_turn_is_the_latest_trunk_one() {
        let mut older = turn("trunk#t1", TRUNK_ID);
        older.children = vec![branch("br_1", "支线", vec![turn("br_1#t2", "br_1")])];
        let newest = turn("trunk#t3", TRUNK_ID);
        let root = branch(TRUNK_ID, "", vec![older, newest]);
        assert_eq!(
            last_trunk_turn(&root).map(|n| n.id.as_str()),
            Some("trunk#t3")
        );
        assert!(last_trunk_turn(&branch(TRUNK_ID, "", vec![])).is_none());
    }

    /// 右栏刷新用：按轮 id 找节点要能走进挂在轮下面的支线。
    #[test]
    fn find_turn_walks_into_branches() {
        let mut parent = turn("trunk#t1", TRUNK_ID);
        parent.children = vec![branch("br_1", "支线", vec![turn("br_1#t2", "br_1")])];
        let root = branch(TRUNK_ID, "", vec![parent]);
        assert_eq!(
            find_turn(&root, "br_1#t2").map(|node| node.id.as_str()),
            Some("br_1#t2")
        );
        assert!(find_turn(&root, "missing").is_none());
    }

    /// 失败判定：没跑完 / 出错 / 完成了但正文为空都算；正常完成且有正文不算。
    #[test]
    fn turn_failed_matches_the_backend_rule() {
        assert!(!turn_failed(&turn("t", TRUNK_ID)));

        let mut crashed = turn("t", TRUNK_ID);
        crashed.end = None;
        assert!(turn_failed(&crashed));

        let mut errored = turn("t", TRUNK_ID);
        errored.end = Some("error".into());
        assert!(turn_failed(&errored));

        let mut empty = turn("t", TRUNK_ID);
        empty.reply = Some("  ".into());
        assert!(turn_failed(&empty));
    }

    /// 结束标签：completed 不显示；崩溃（没有 turn/end）说「没跑完」。
    #[test]
    fn end_tag_only_for_abnormal_endings() {
        assert_eq!(end_tag(&turn("t", TRUNK_ID)), None);
        let mut crashed = turn("t", TRUNK_ID);
        crashed.end = None;
        assert_eq!(end_tag(&crashed).as_deref(), Some("没跑完"));
        let mut aborted = turn("t", TRUNK_ID);
        aborted.end = Some("aborted".into());
        assert_eq!(end_tag(&aborted).as_deref(), Some("被中断"));
    }

    /// 过程行：只有真有步才出现；有工具才报工具次数。
    #[test]
    fn step_hint_hides_when_no_steps() {
        let mut node = turn("t", TRUNK_ID);
        assert_eq!(step_hint(&node), None);

        node.steps = vec![ariadne_pipeline::chat::tree::TurnStep {
            step: 1,
            thinking: None,
            calls: Vec::new(),
        }];
        node.duration_ms = Some(125_000);
        assert_eq!(step_hint(&node).as_deref(), Some("2分5秒 · 1 步"));
    }

    /// 换节措辞：收束带层号与收束点；生成阶段不带。
    #[test]
    fn phase_wording_matches_the_web() {
        let converge = SectionPhase::Converge {
            level: 2,
            total: 3,
            label: "装饰器".into(),
            trunk: false,
        };
        assert_eq!(phase_text(Some(&converge)), "收束摘要 · 第 2/3 层");
        assert_eq!(phase_target(&converge).as_deref(), Some("支线「装饰器」"));
        let trunk = SectionPhase::Converge {
            level: 3,
            total: 3,
            label: "主干".into(),
            trunk: true,
        };
        assert_eq!(phase_target(&trunk).as_deref(), Some("主干（最后一级）"));
        assert_eq!(phase_text(Some(&SectionPhase::Generate)), "正在生成");
        assert_eq!(phase_target(&SectionPhase::Generate), None);
    }

    /// 支线编号从分支 id 的数字后缀来；主干与非 `br_N` 形状不显示。
    #[test]
    fn branch_number_reads_the_stable_id() {
        assert_eq!(branch_number("br_1"), Some(1));
        assert_eq!(branch_number("br_12"), Some(12));
        assert_eq!(branch_number(TRUNK_ID), None);
        assert_eq!(branch_number("br_x"), None);
    }

    /// 支线名取第一轮用户那句；没有轮退回标签，再退「新支线」。
    #[test]
    fn branch_label_prefers_content() {
        let with_turn = branch("br_1", "旧标签", vec![turn("br_1#t1", "br_1")]);
        assert_eq!(branch_label(&with_turn), "问一句");
        let empty = branch("br_2", "旧标签", vec![]);
        assert_eq!(branch_label(&empty), "旧标签");
        let anonymous = branch("br_3", "", vec![]);
        assert_eq!(branch_label(&anonymous), "新支线");
    }
}
