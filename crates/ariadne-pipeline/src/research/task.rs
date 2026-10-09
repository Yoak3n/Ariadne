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
        Stage::Retrieve => String::from(
            "执行【检索】阶段。本轮给了 web_search / fetch_source 工具时**必须真检索**：\
             先用 web_search 找目录级来源（官方文档 / 经典教程的目录结构），\
             再对每一条要写进来源清单的 URL 调 fetch_source **真抓一次**——\
             只有抓过的来源才带 content_hash，才允许标【锚定】或【目录级】；\
             抓不到、或返回「命中反爬/验证页」的，换一条来源，不要写进清单。\
             需要跨多个子题并行取材时，可用 spawn_research **批量派发子探测**\
             （一次至多 4 条 task，一题一条；子简报与抓取记录会回收给你汇总才写进来源清单；\
             框架/结构决策自己做，囧不派给子探测）。\
             本轮**没有**检索工具时（未配置检索后端）：退回凭已有知识列候选，\
             全部标【参考】并注明「待联网核验」。\
             最后提取 20–50 个候选概念，并按阶段提示词给出 sources 的 JSON 块。",
        ),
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
来源必须带 fingerprint（回溯用）；术语 prereqs 只能引用本块 terms 里出现过的术语；术语 source 只能引用本块 sources 里的 id；id 在本块内唯一。"#,
        cal.to_line()
    )
}
