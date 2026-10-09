//! 每阶段的用户消息（非交互调稳运行：用户不在场的阶段按已定校准推进）。
//!
//! 硬约束走**任务消息层 + 自查回显**（提示词只引导）：JSON 契约与自查清单都写在这里。
//!
//! 从 `cli/task.rs` 搬到线① 领域模块：它只服务生成线，是这条线的「材料」之一。

use crate::calibration::Calibration;
use crate::pipeline::Stage;

/// 组装某阶段的用户消息。
pub(super) fn stage_task(domain: &str, stage: Stage, cal: &Calibration) -> String {
    match stage {
        Stage::Disambiguate => format!(
            "领域：{domain}。执行【消歧】阶段。本次为管线调稳运行（用户不在场）：\
             给出你会问的澄清问题，并基于最常见假设说明你将采用的领域理解。"
        ),
        Stage::Calibrate => format!(
            "执行【校准】阶段。用户不在场：给出 3–5 道选择题，并按**已定校准**作答：{}。\
             {}校准只定深浅与次序，不砍分支。",
            cal.to_line(),
            if cal.is_placeholder() {
                "（注意：本次三参数为代填假设，待用户回填后复验。）"
            } else {
                "（本次三参数为用户回填值。）"
            }
        ),
        Stage::Plan => format!(
            "领域：{domain}。执行【研究计划】阶段：把要弄清的事拆成覆盖型子问题列表（{}–{} 条，\
             面向一级分支的核验与取材），用 **submit_plan 一次提交全部**——提交后计划进入逐条执行，\
             之后不再改。每条给 question（要回答什么）；能给 search_hint（检索式 / 来源方向）与 \
             target_grade（锚定 / 目录级 / 参考）就写上。子问题彼此独立、可任意顺序执行，\
             不要写「先……再……」的串行依赖；计划面向取材（拿到可核验来源），不是框架设计。",
            ariadne_agent::domain::MIN_PLAN_STEPS,
            ariadne_agent::domain::MAX_PLAN_STEPS
        ),
        // 检索执行是**有界循环**：逐 step 的任务消息由循环构造（investigate::step_task），
        // 这里给的是同一段前缀（防止有调用方绕过循环直接用本函数的单点设定）。
        Stage::Investigate => String::from(super::investigate::PREAMBLE),
        // 分章规格的任务消息带图谱摘要（digest），由 spec 阶段自行构造
        // （step_task 同款：硬清单放任务消息层）。
        Stage::Spec => String::from(super::spec::PREAMBLE),
        Stage::Build => build_task(cal),
        Stage::Deliver => String::from(
            "执行【交付】阶段。输出：全景图（节点+依赖边+依据等级）、术语表、路径、建议下一步。\
             其中『环境与工具（指引）』五条（安装/编辑器IDE/终端/venv+pip/Git 基础）必须逐条可见，\
             缺一即交付不合格。",
        ),
    }
}

/// 构建阶段消息：结构预算 + 指引组硬清单 + 自查回显 + JSON 契约。
fn build_task(cal: &Calibration) -> String {
    format!(
        r#"执行【构建】阶段。基于前面阶段的产出：骨架 → 叶子 → 依赖边 → 术语表 → 路径，
严格遵守全景图预算（20–40 节点、深度 ≤3）。已定校准：{}（校准只定深浅与次序，不砍分支）。
硬性清单（缺一即不合格）：产出必须含『环境与工具（指引）』条目组五条全列——
①安装 Python ②编辑器/IDE ③终端基础 ④venv+pip ⑤Git 基础；全部【指引】级，只给获取与上手指引，不展开教学。
输出前先原样输出逐条自查（✓/✗：一级分支 5–8 个；节点 20–40；深度 ≤3；五条指引齐；依赖边=前置→后继；证据词表=【锚定依据】【仅联网源】【属推断待验】；来源等级=【锚定】【目录级】【参考】；术语前置可解析；每个术语都有 definition），再交正文。
正文末尾必须附一个 ```json 围栏块承载结构化图谱（机器读取，工具层校验，缺块即不合格）：
{{"nodes":[{{"id":"图内短id","label":"节点名","parent":"父id（根省略）","depth":1,"tier":"指引","evidence":"属推断待验","summary":"一句话","sources":["S1"]}}],
 "edges":[{{"pre":"前置id","suc":"后继id","kind":"prereq"}}],
 "terms":[{{"term":"术语","definition":"≤15 字的一句话解释（每个术语都要写）","familiarity":"没见过","node":"节点id","prereqs":["前置术语名"],"source":"S1"}}],
 "path":["建议起点节点id"],
 "sources":[{{"id":"S1","title":"来源标题","url":"网址（无则省略该字段）","grade":"目录级","fingerprint":"章节/定位指纹"}}],
 "path_entries":[{{"kind":"pending","node":"节点id","note":"待补说明"}}]}}
约束：depth 与父链一致（根=1）；evidence 只能取 锚定依据/仅联网源/属推断待验；grade 只能取 锚定/目录级/参考；
证据硬门槛：标【锚定依据】的节点必须挂真抓过的来源、标【锚定】的来源必须真抓过且带网址——拿不出就降级（【仅联网源】/【属推断待验】/【目录级】/【参考】），否则整块拒收；
来源必须带 fingerprint（回溯用）；术语 prereqs 只能引用本块 terms 里出现过的术语；术语 source 只能引用本块 sources 里的 id；id 在本块内唯一。"#,
        cal.to_line()
    )
}
