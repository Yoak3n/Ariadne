//! 列与行段的分配：画布上的列不是分给某条支线一辈子的，而是一串**被占用的行区间**。
//!
//! 支线只占自己那几行；这段结束后，同一列下方的空位可以被后面岔出的支线复用。
//! 选列时左右两侧都看，按「往下让几行 vs 往外跳一列」取绕路更少的那一侧。
//!
//! 纯函数（不改画布状态），由 `layout` 的遍历调用。

/// 多占一列折算成多少行。
const COLUMN_COST: f32 = 1.0;

/// 一段被占用的行（含两端）：`col` 列从 `start` 到 `end` 已经放了卡片。
#[derive(Debug, Clone, Copy)]
pub struct Lane {
    pub col: i32,
    pub start: u32,
    pub end: u32,
}

/// 给一条支线选列与起始行（第一个轮上面那一行），并把这段行占住。
///
/// 候选列两侧都看：主干按 `prefer_right` 左右交替；支线先看靠主干的一侧、
/// 再看自己外侧。每个候选列找它最早的可行起点，取「行偏移 + 多跳的列数」最小的。
pub fn allocate(
    lanes: &mut Vec<Lane>,
    parent_col: i32,
    desired: u32,
    span: u32,
    prefer_right: bool,
) -> (i32, u32) {
    debug_assert!(span > 0, "空支线不占列");
    let mut best: Option<(f32, i32, u32)> = None;
    for col in candidate_columns(parent_col, prefer_right) {
        let anchor = earliest_free(lanes, col, desired, span);
        let drift = (anchor - desired) as f32;
        let extra = ((col - parent_col).abs() as f32 - 1.0).max(0.0);
        let cost = drift + COLUMN_COST * extra;
        if best.is_none_or(|(best_cost, _, _)| cost < best_cost - f32::EPSILON) {
            best = Some((cost, col, anchor));
        }
    }
    let (_, col, anchor) = best.expect("候选列不会为空");
    lanes.push(Lane {
        col,
        start: anchor + 1,
        end: anchor + span,
    });
    (col, anchor)
}

/// 候选列（按偏好顺序）：主干两侧交替；支线先看靠主干的一侧，再看自己外侧。
fn candidate_columns(parent_col: i32, prefer_right: bool) -> Vec<i32> {
    if parent_col == 0 {
        return if prefer_right {
            vec![1, -1, 2, -2]
        } else {
            vec![-1, 1, -2, 2]
        };
    }
    let side = parent_col.signum();
    let mut out = Vec::with_capacity(3);
    let inward = parent_col - side;
    // 第 0 列是主干，不能穿过去。
    if inward != 0 {
        out.push(inward);
    }
    out.push(parent_col + side);
    out.push(parent_col + 2 * side);
    out
}

/// 这一列从 `desired` 起，哪一行开始能放下 `span` 行（让开已占的行段）。
/// 返回的是「第一个轮上面那一行」。
fn earliest_free(lanes: &[Lane], col: i32, desired: u32, span: u32) -> u32 {
    let mut anchor = desired;
    loop {
        let mut bumped = false;
        for lane in lanes.iter().filter(|lane| lane.col == col) {
            let start = anchor + 1;
            let end = anchor + span;
            if start <= lane.end && end >= lane.start {
                anchor = lane.end;
                bumped = true;
            }
        }
        if !bumped {
            return anchor;
        }
    }
}
