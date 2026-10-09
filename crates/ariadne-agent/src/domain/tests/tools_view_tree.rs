//! `view_tree`：骨架 / 下钻 / 缺失三态。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;

#[tokio::test]
async fn view_tree_lists_outline_then_drills_down() {
    let tool = ViewTreeTool::new(view());
    let ctx = Context::root();

    // 无参数 → 骨架：根 + 一级分支
    let outline = tool
        .execute(&ctx, &run_with("view_tree", serde_json::json!({})))
        .await
        .unwrap();
    assert!(outline.content.contains("图谱骨架"));
    assert!(outline.content.contains("Python 入门"));
    assert!(outline.content.contains("函数"), "{}", outline.content);

    // 带 node → 细节：子节点、来源、卡片、术语（含未接触前置）、待补
    let detail = tool
        .execute(
            &ctx,
            &run_with("view_tree", serde_json::json!({ "node": "函数" })),
        )
        .await
        .unwrap();
    assert!(
        detail.content.contains("子节点：作用域"),
        "{}",
        detail.content
    );
    assert!(detail.content.contains("可用来源：流畅的 Python"));
    assert!(detail.content.contains("关联卡片：装饰器"));
    assert!(
        detail.content.contains("闭包（前置未接触：作用域）"),
        "{}",
        detail.content
    );
    assert!(detail.content.contains("未解决待补：想搞懂闭包"));

    // 找不到 → 明确说没有，并给下一条指令
    let missing = tool
        .execute(
            &ctx,
            &run_with("view_tree", serde_json::json!({ "node": "协程" })),
        )
        .await
        .unwrap();
    assert!(missing.content.contains("图上没有「协程」"));
}
