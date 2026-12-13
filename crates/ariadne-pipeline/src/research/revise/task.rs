//! 修订阶段的任务消息：用户要求原文放最前，后面是摘要与硬约束。

use crate::graph::MAX_DEPTH;

/// 组一轮修订的任务消息。
///
/// 用户要求放最前是刻意的：模型对第一段的权重最高；放在摘要后面容易被图谱细节带跑。
pub fn revision_task(
    requirement: &str,
    digest: &str,
    node_count: usize,
    branch_count: usize,
    user_shaped: bool,
) -> String {
    let structure = if user_shaped {
        format!(
            "- 分支数由用户框架决定（当前 {branch_count} 个），不要为了凑 5–8 增删分支；\
             深度 ≤{MAX_DEPTH}；节点名全图唯一；恰好一个根。\n\
             节点总数按内容需要，不设硬上限（当前 {node_count} 个）。\n"
        )
    } else {
        format!(
            "- 一级分支 5–8（当前 {branch_count}）；深度 ≤{MAX_DEPTH}；节点名全图唯一；恰好一个根。\n\
             节点总数按内容需要，不设硬上限（当前 {node_count} 个）。\n\
             - 要加一个一级分支，先合并 / 撤下另一个；否则把新节点挂到现有分支下当首节。\n"
        )
    };
    format!(
        "用户对当前课程提出的修改要求（原文，先读它；只改它点到的范围）：\n\
         > {requirement}\n\n\
         执行【课程修订】。下面是当前图谱 / 分章规格 / 来源 / 上一节正文：\n\n\
         {digest}\n\
         ## 硬约束（编排层会按整张图校验；违反就整份拒收）\n\
         {structure}\
         - 新节点没有可核验来源就标【属推断待验】；可以先用 fetch_source 抓新页，\
           sources 写已有来源 id 或你刚抓过的 URL（编排层会先落库再解析），不要新编。\n\
         - 规格写 objectives / scope_in / scope_out / acceptance；\n\
           `role` / `order_index` / `prereqs` 不要写——编排层按深度、阅读序、依赖边重算。\n\
         - 每条改动给 reason；旧主线卡 / 会话 / 知识卡不删。\n\
         - 结构约束做不到，就交空改动 + notes，写清要先并 / 撤哪一支。\n\n\
         ## 交付\n\
         调用 submit_course_revision 一次提交完整改动清单；正文只写改了哪几处、为什么。\n"
    )
}
