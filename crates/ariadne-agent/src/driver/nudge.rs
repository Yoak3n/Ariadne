//! 落笔提醒：连续多步只调工具、不写正文时，往下一步塞一句提醒。
//!
//! 适用场景是**教学轮**：模型拿到材料后容易一直查下去（实测主线一轮 34 步、
//! 60 次工具才动笔），而它每一步都「有理有据」，驱动器没有理由拦。提醒不是
//! 硬拦工具，只是把「该写了」放进下一步的用户消息里——措辞由装配方给（本模块
//! 只管机制），研究线的批量建图不该被它打断。
//!
//! 投递走 inbox 的 next-step 队列（和用户插话同一条路），且必须**在工具执行成功
//! 之后**才塞：取消/中断时不能把提醒漏进下一轮。

/// 落笔提醒策略。
#[derive(Debug, Clone, Copy)]
pub struct WriteNudge {
    /// 连续多少个「只调工具、没写正文」的 step 后提醒（第 2 倍时再提醒一次）。
    pub after_tool_steps: u32,
    /// 第一次提醒的文案。
    pub first: &'static str,
    /// 第二次（加重）提醒的文案。
    pub second: &'static str,
}

impl cos::core::Service for WriteNudge {
    const NAME: &'static str = "ariadne/write-nudge";
}

impl WriteNudge {
    /// 走到第 `count` 个连续工具步时该不该提醒；`None` = 这一步不提醒。
    pub fn message(&self, count: u32) -> Option<&'static str> {
        if count == self.after_tool_steps {
            Some(self.first)
        } else if count == self.after_tool_steps.saturating_mul(2) {
            Some(self.second)
        } else {
            None
        }
    }
}
