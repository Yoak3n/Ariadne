//! 思维导图布局（tidy tree，XMind 式）：根在左、一层一条竖带；叶子按出现顺序占坑，
//! 父取孩子的中位，子树不互相穿插。与 web 版 `shared/lib/mindmap.ts` 同口径——
//! 布局算一次存下来，不做力导向（每帧物理既是性能黑洞，也让卡片在眼皮底下飘）。
//!
//! 纯函数：不碰 gpui、不碰 IO——可 `cargo test`。

use std::collections::HashSet;

/// 层间距（相邻两层的 x 差），与 web 版同值。
pub(crate) const GAP_X: f32 = 240.0;
/// 叶子之间的纵向间距，与 web 版同值。
pub(crate) const GAP_Y: f32 = 58.0;

/// 布局输入：只认 id 与孩子。
#[derive(Debug, Clone)]
pub(crate) struct TreeNode {
    pub id: String,
    pub children: Vec<TreeNode>,
}

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Placed {
    pub id: String,
    pub x: f32,
    pub y: f32,
    /// 层级（根 = 0）。
    pub depth: u32,
    pub parent: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Layout {
    pub list: Vec<Placed>,
    pub width: f32,
    pub height: f32,
}

/// 算一片树的整齐布局（森林：多根并排铺下去）。防御性去重：脏数据不炸递归。
pub(crate) fn tidy_layout(roots: &[TreeNode]) -> Layout {
    let mut list: Vec<Placed> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut slot: usize = 0;
    for root in roots {
        if seen.contains(&root.id) {
            continue;
        }
        walk(root, 0, None, &mut slot, &mut seen, &mut list);
    }
    let width = list.iter().map(|p| p.x).fold(0.0_f32, f32::max);
    let height = list.iter().map(|p| p.y).fold(0.0_f32, f32::max);
    Layout {
        list,
        width,
        height,
    }
}

/// 返回本子树的纵向中心。
fn walk(
    node: &TreeNode,
    depth: u32,
    parent: Option<&str>,
    slot: &mut usize,
    seen: &mut HashSet<String>,
    list: &mut Vec<Placed>,
) -> f32 {
    seen.insert(node.id.clone());
    let kids: Vec<&TreeNode> = node
        .children
        .iter()
        .filter(|c| !seen.contains(&c.id))
        .collect();
    let y = if kids.is_empty() {
        let y = *slot as f32 * GAP_Y;
        *slot += 1;
        y
    } else {
        let centers: Vec<f32> = kids
            .iter()
            .map(|c| walk(c, depth + 1, Some(&node.id), slot, seen, list))
            .collect();
        (centers[0] + centers[centers.len() - 1]) / 2.0
    };
    list.push(Placed {
        id: node.id.clone(),
        x: depth as f32 * GAP_X,
        y,
        depth,
        parent: parent.map(str::to_string),
    });
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: &str) -> TreeNode {
        TreeNode {
            id: id.into(),
            children: Vec::new(),
        }
    }

    fn node(id: &str, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            id: id.into(),
            children,
        }
    }

    #[test]
    fn leaves_stack_by_slot() {
        let tree = node("root", vec![leaf("a"), leaf("b")]);
        let layout = tidy_layout(&[tree]);
        let y_of = |id: &str| {
            layout
                .list
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.y)
                .unwrap()
        };
        assert_eq!(y_of("a"), 0.0);
        assert_eq!(y_of("b"), GAP_Y);
        // 父取孩子中位
        assert_eq!(y_of("root"), (0.0 + GAP_Y) / 2.0);
        // 深度带
        assert_eq!(
            layout.list.iter().find(|p| p.id == "root").map(|p| p.depth),
            Some(0)
        );
        assert_eq!(
            layout.list.iter().find(|p| p.id == "a").map(|p| p.depth),
            Some(1)
        );
    }

    #[test]
    fn forest_stacks_roots_without_overlap() {
        let a = node("a", vec![leaf("a1")]);
        let b = leaf("b");
        let layout = tidy_layout(&[a, b]);
        let y_of = |id: &str| {
            layout
                .list
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.y)
                .unwrap()
        };
        // a1 占槽 0，a 中位 0；b 是下一片森林的叶，占槽 1——两根不重叠
        assert_eq!(y_of("a1"), 0.0);
        assert_eq!(y_of("a"), 0.0);
        assert_eq!(y_of("b"), GAP_Y);
    }

    /// 环防御：同一个 id 出现两次不炸、不重复布局。
    #[test]
    fn duplicate_ids_are_laid_out_once() {
        let a = node("a", vec![leaf("a1")]);
        let a2 = node("a", vec![leaf("a1")]);
        let layout = tidy_layout(&[a, a2]);
        assert_eq!(layout.list.iter().filter(|p| p.id == "a").count(), 1);
        assert_eq!(layout.list.iter().filter(|p| p.id == "a1").count(), 1);
    }
}
