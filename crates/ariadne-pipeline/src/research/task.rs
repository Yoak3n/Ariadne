//! 每阶段的用户消息（非交互调稳运行：用户不在场，按领域本身推进）。
//!
//! 硬约束走**任务消息层 + 自查回显**（提示词只引导）：JSON 契约与自查清单都写在这里。
//!
//! 从 `cli/task.rs` 搬到线① 领域模块：它只服务生成线，是这条线的「材料」之一。

use super::references::ReferenceEntry;
use super::textbook;
use crate::run::Stage;

/// 组装某阶段的用户消息。
///
/// `fetched_urls` 是「已真抓过的来源清单」（本轮台账 ∪ 历史已抓）——**构建阶段
/// 必不可少**：证据门槛按它验收，而模型无从得知台账里有什么；其他阶段不用它。
/// `workspace` 是真实工作区绝对路径——消歧阶段开头告诉模型一次，保证它对文件
/// 位置的认知与磁盘一致（slug 化后文件名与领域名不同形，模型不猜路径）。
/// `references` 是用户主动传入的参考资料（已抽取到工作区；空 = 本次没有）。
/// `brief` 是澄清阶段确认的需求；`framework` 是用户框架摘要（空 = 从目标生成）。
#[allow(clippy::too_many_arguments)]
pub(super) fn stage_task(
    domain: &str,
    stage: Stage,
    fetched_urls: &[String],
    workspace: &str,
    references: &[ReferenceEntry],
    brief: &str,
    framework: &str,
    extra: &str,
) -> String {
    let study = super::references::study_block(references);
    let citation = super::references::citation_block(references);
    let textbook = textbook::block(textbook::primary(references), workspace);
    let brief_block = block("学习需求澄清（用户已确认）", brief);
    let framework_block = if framework.trim().is_empty() {
        String::new()
    } else {
        format!("\n{}\n", framework.trim())
    };
    let has_framework = !framework.trim().is_empty();
    let coverage = if has_framework {
        "**用户已经给了框架：计划必须覆盖框架里的每个节点（尤其叶节点/节），不要另起结构、不要改用户给的树。**"
    } else {
        "计划面向取材（拿到可核验来源），不是框架设计。"
    };
    let interaction = if brief.trim().is_empty() {
        "本次是批处理运行；**没有明确起点时按零基础处理**，不要假设用户有编程基础。\
         遇到会改变框架或取材方向的关键分歧，用 `ask_user` 发一张小表单一次问完（如果本阶段提供了这个工具）。"
    } else {
        "用户已经在澄清对话里回答过；**不要重复问 brief 已覆盖的内容**，只补问 brief 没覆盖、\
         且会影响框架/取材的关键点。需要用户拍板时用 `ask_user` 一次问完（如果本阶段提供了这个工具）。"
    };
    match stage {
        Stage::Disambiguate => format!(
            "用户的学习需求：{domain}\n执行【消歧】阶段。**先根据需求与参考资料总结课程名**：\
             调用 `submit_course_title` 提交一个 2–24 字的课程名（像领域名，如「Python 异步编程」；\
             不要照抄整段需求）。然后给出你会问的澄清问题，并基于最常见假设说明你将采用的领域理解。\
             {interaction}\
             \n**用参考资料判断用户意图**：想学什么、范围多宽、深浅、偏体系还是实操、\
             材料之间是否冲突；把推断写进正文。材料能回答的不要提问，只对材料没覆盖或\
             互相冲突的地方提澄清问题。{brief_block}{framework_block}\n{study}\n{textbook}\
             \n研究工作区：{workspace}（fs 工具的相对路径都相对它解析；后续引用\
             笔记/来源文件路径以此为准）。命名规则：你写的笔记文件名一律用 ASCII \
             小写字母/数字与 - _ .（如 notes-event-loop.md）——不收空格、中文、\
             大写，不合规则的写盘会被工具层拒收。"
        ),
        Stage::Plan => format!(
            "领域：{domain}。执行【研究计划】阶段：把要弄清的事拆成覆盖型子问题列表（{}–{} 条，\
             面向一级分支的核验与取材），用 **submit_plan 一次提交全部**——提交后计划进入逐条执行，\
             之后不再改。每条给 question（要回答什么）；能给 search_hint（检索式 / 来源方向）与 \
             target_grade（锚定 / 目录级 / 参考）就写上。子问题彼此独立、可任意顺序执行，\
             不要写「先……再……」的串行依赖；{coverage}\
             {brief_block}{framework_block}\n{study}\n{textbook}",
            ariadne_agent::domain::MIN_PLAN_STEPS,
            ariadne_agent::domain::MAX_PLAN_STEPS
        ),
        // 检索执行是**有界循环**：逐 step 的任务消息由循环构造（investigate::step_task），
        // 这里给的是同一段前缀（防止有调用方绕过循环直接用本函数的单点设定）。
        Stage::Investigate => String::from(super::investigate::PREAMBLE),
        // 分章规格的任务消息带图谱摘要（digest），由 spec 阶段自行构造
        // （step_task 同款：硬清单放任务消息层）。
        Stage::Spec => String::from(super::spec_task::PREAMBLE),
        Stage::Build => build_task(
            fetched_urls,
            &citation,
            &study,
            &textbook,
            &brief_block,
            &framework_block,
            extra,
        ),
        Stage::Deliver => format!(
            "执行【交付】阶段。输出：全景图（节点+依赖边+依据等级）、术语表、路径、建议下一步。\
             图谱里的环境与工具类节点（如有）要逐条可见——它们和别的节点一样是正式章节；\
             图谱里没有这类节点时不要凭空补。交付时对照参考资料的主干，材料覆盖不足的地方\
             在未覆盖清单里说清楚。{brief_block}{framework_block}\n{study}\n{textbook}\n{extra}"
        ),
    }
}

/// 有内容才加一段带标题的块（空 brief 不占位）。
fn block(label: &str, text: &str) -> String {
    if text.trim().is_empty() {
        String::new()
    } else {
        format!("\n## {label}\n{}\n", text.trim())
    }
}

/// 构建阶段消息：结构预算 + 已抓来源清单 + 用户参考资料清单 + 自查回显 + JSON 契约。
fn build_task(
    fetched_urls: &[String],
    citation: &str,
    study: &str,
    textbook: &str,
    brief_block: &str,
    framework_block: &str,
    extra: &str,
) -> String {
    // 清单有上限：极端情况下台账几百条会吃掉任务消息，80 条对几十个节点的图谱足够
    let mut list = String::new();
    for url in fetched_urls.iter().take(80) {
        list.push_str(&format!("- {url}\n"));
    }
    if fetched_urls.len() > 80 {
        list.push_str(&format!("- …（另有 {} 条，略）\n", fetched_urls.len() - 80));
    }
    let fetched_hint = if fetched_urls.is_empty() {
        "（本轮没有已真抓的网页来源——联网来源只能标【目录级】或【参考】；\
         用户提供的可读资料仍可标【锚定】。）"
            .to_string()
    } else {
        format!(
            "已真抓过的来源（标【锚定】的 URL 必须**逐字**取自这份清单，清单外一律降级为\
             【目录级】/【参考】，否则整块拒收）：\n{list}"
        )
    };
    format!(
        r#"执行【构建】阶段。基于前面阶段的产出：骨架 → 叶子 → 依赖边 → 术语表 → 路径，
严格遵守全景图结构：**恰好 1 个领域总根节点**（一级分支 5–8 个、全部挂在总根下）；默认 3 层，只有某个分支一层说不清时才继续细分（最多第 5 层，不要每支都加）。节点数按内容需要定，**不设固定上限**——一节能讲清就不再拆，也不要为了凑数加节点。
环境与工具类内容（安装/编辑器/终端/包管理等）若该领域有，按该领域实际工具以【指引】级入图；**不是硬性要求**，不校验具体条目，也不要点名其他领域的工具。
{extra}
{brief_block}
{framework_block}
输出前先原样输出逐条自查（✓/✗：恰好 1 个根节点；一级分支 5–8 个；默认 3 层、需要时最多 5 层且 depth 与父链一致；前置边=前置→后继、related 是横向关联；每条边都有 note；证据词表=【锚定依据】【仅联网源】【属推断待验】；来源等级=【锚定】【目录级】【参考】；术语前置可解析；每个术语都有 definition），再交正文。正文只写自查与取舍说明，**不要把图谱 JSON 写进正文**。
图谱用 `submit_graph` **分批提交**（可多次调用，按 id 合并；每批节点 ≤12、边/术语/来源/路径记录 ≤20）：
- nodes：id（图内短 id）/ label / parent（根省略）/ depth / tier / evidence / summary / sources；
- edges：pre / suc / kind（prereq | related）/ note（为什么，≤30 字）；
- terms：term / aliases（0–3 个常见叫法，可选）/ definition（≤15 字，每个都要写）/ familiarity / node / prereqs / source；
- sources：id / title / url（无则省略）/ grade / fingerprint；path：建议起点与前几步的节点 id；
- path_entries：kind（digression | pending）/ node / note。
**全部提交完后必须调用 `finish_graph` 收尾**；结构校验与证据门槛由编排层做，不合规会打回重做；教材锚点只做提示，不拒收。
约束：depth 与父链一致（根=1）；edge kind 只能取 prereq / related；evidence 只能取 锚定依据/仅联网源/属推断待验；grade 只能取 锚定/目录级/参考；
证据硬门槛：标【锚定依据】的节点必须挂可核验来源（真抓过的网页，或用户提供的可读资料）；\
标【锚定】的来源必须真抓过且带网址，或指纹逐字对得上用户资料——拿不出就降级（【仅联网源】/【属推断待验】/【目录级】/【参考】），否则整块拒收；
{fetched_hint}
{citation}
{study}
{textbook}
来源必须带 fingerprint（回溯用）；术语 prereqs 只能引用本块 terms 里出现过的术语；术语 source 只能引用本块 sources 里的 id；id 在本块内唯一。"#,
        fetched_hint = fetched_hint,
        citation = citation,
        study = study,
        textbook = textbook,
        extra = extra,
        brief_block = brief_block,
        framework_block = framework_block
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary_entry() -> ReferenceEntry {
        ReferenceEntry {
            title: "xv6 book".into(),
            source: "/tmp/xv6-book.pdf".into(),
            file: "references/01-xv6-book.md".into(),
            content_hash: "abc123".into(),
            chars: 100,
            kind: "pdf".into(),
            truncated: false,
            snippet: "第 1 章".into(),
            preview: "第 1 章".into(),
            readable: true,
            note: None,
            primary: true,
        }
    }

    #[test]
    fn build_task_carries_the_textbook_block() {
        let primary = primary_entry();
        let block = textbook::block(Some(&primary), "/tmp/ws");
        let text = build_task(&[], "来源清单", "参考资料索引", &block, "", "", "");
        assert!(text.contains("教材骨架"));
        assert!(text.contains("xv6 book"));
        assert!(text.contains("locator"));
        assert!(text.contains("参考资料索引"), "构建也要看到资料索引");
    }
}
