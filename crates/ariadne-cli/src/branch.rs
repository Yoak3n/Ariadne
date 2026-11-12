//! `branch`：支线（树状会话）操作——看树 / 开 / 折叠。
//!
//! 支线的对话不回流主干，只有折叠摘要回流主干视野（设计 5.9）。

use std::path::PathBuf;

use cos::session::BranchNode;
use cos::AppError;

use super::BranchArgs;
use ariadne_pipeline::chat::branch;
use ariadne_pipeline::run::emit;
use ariadne_pipeline::run::PipelineEvent;

/// 按参数分派：无 `--open` / `--close` 即列树。
pub(super) fn run(args: BranchArgs) -> Result<(), AppError> {
    let dir = PathBuf::from(args.dir.unwrap_or_else(|| {
        ariadne_pipeline::run::app_data_dir()
            .join(format!(
                "chat-{}",
                ariadne_pipeline::run::slugify_domain(&args.domain)
            ))
            .display()
            .to_string()
    }));

    if let Some(label) = args.open {
        let id = branch::open_branch(&dir, &args.domain, &label, args.parent.as_deref(), None)
            .map_err(AppError::Other)?;
        let where_ = args.parent.as_deref().unwrap_or("主干");
        emit(&PipelineEvent::Note {
            stage: "branch",
            message: format!(
                "已开支线 {id}（{label}，挂在 {where_} 下）；用 `chat --branch {id}` 在里面说话"
            ),
        });
        return Ok(());
    }

    if let Some(id) = args.close {
        let summary = args
            .summary
            .ok_or_else(|| AppError::Other(format!("折叠 {id} 需要 --summary \"一句话结论\"")))?;
        branch::close_branch(&dir, &args.domain, &id, &summary).map_err(AppError::Other)?;
        emit(&PipelineEvent::Note {
            stage: "branch",
            message: format!("已折叠 {id}：{summary}（摘要已进主干视野）"),
        });
        return Ok(());
    }

    let tree = branch::branch_tree(&dir, &args.domain).map_err(AppError::Other)?;
    println!("{}", render(&tree, 0));
    Ok(())
}

/// 把会话树渲染成人读的缩进文本。
fn render(node: &BranchNode, depth: usize) -> String {
    let indent = "  ".repeat(depth);
    let label = match (&node.id, &node.closed) {
        (None, _) => "主干".to_string(),
        (Some(id), Some(summary)) => format!("{id}  {}（已折叠：{summary}）", node.label),
        (Some(id), None) => format!("{id}  {}（进行中）", node.label),
    };
    let mut out = format!("{indent}- {label}\n");
    for child in &node.children {
        out.push_str(&render(child, depth + 1));
    }
    out
}
