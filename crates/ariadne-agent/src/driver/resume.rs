//! 同轮续跑请求：失败恢复时由装配方置位，驱动器下一个 turn **不新开一轮**。
//!
//! 失败的一轮（模型请求报错 / 进程中断）在会话日志里已经留下 `turn/start` 与
//! 若干 step；「重试本节」要的是把这一轮补完，而不是在它后面再长一张卡。装配方
//! 先把日志尾部的 `turn/end` 摘掉（见 `ariadne-pipeline` 的 `chat::session`），再
//! 把轮号放进本服务；驱动器消费一次后按同一个轮号继续 step，收尾照常写
//! `turn/end`——日志里始终只有一对 `turn/start` ↔ `turn/end`。
//!
//! 标志用 `Arc<AtomicU32>`：`AgentCore` 会被驱动器任务克隆，标志必须跟着克隆共享，
//! 否则驱动任务清掉的是自己那份，下一次 `run_turn` 又会把上一轮再续一遍。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cos::session::{Session, SessionEventData};

use super::core::{LoopError, Phase};

/// 续跑请求（`0` = 没有请求；turn 号从 1 起）。
#[derive(Debug, Clone, Default)]
pub struct ResumeTurn(Arc<AtomicU32>);

impl ResumeTurn {
    /// 请求续跑指定轮。
    pub fn request(&self, turn: u32) {
        self.0.store(turn, Ordering::SeqCst);
    }

    /// 取走请求（驱动器消费一次；`None` = 正常新开一轮）。
    pub fn take(&self) -> Option<u32> {
        match self.0.swap(0, Ordering::SeqCst) {
            0 => None,
            turn => Some(turn),
        }
    }
}

impl cos::core::Service for ResumeTurn {
    const NAME: &'static str = "ariadne/resume-turn";
}

/// 开始本轮：定轮号 / 起始 step，并写 `turn/start`；返回本轮轮号。
///
/// 续跑：不递增轮号、不写 `turn/start`，step 从该轮最后一个 step 之后接着编号；
/// 正常轮：递增轮号并写 `turn/start`。
pub(super) fn begin(
    resume: Option<u32>,
    session: &Session,
    phase: &Mutex<Phase>,
) -> Result<u32, LoopError> {
    let resume_step = resume.map(|turn| last_step_of(session, turn));
    let turn = {
        let mut phase = phase.lock().unwrap();
        match &mut *phase {
            Phase::Running { turn, step, .. } => match resume {
                Some(resumed) => {
                    *turn = resumed;
                    *step = resume_step.unwrap_or(0);
                    resumed
                }
                None => {
                    *turn += 1;
                    *turn
                }
            },
            _ => return Err(LoopError::NotRunning),
        }
    };
    if resume.is_none() {
        session.append(SessionEventData::TurnStart { turn });
    }
    Ok(turn)
}

/// 某一轮最后一个 step 号（续跑从它之后接着编号；`0` = 这一轮还没跑过 step）。
fn last_step_of(session: &Session, turn: u32) -> u32 {
    session
        .events()
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::StepStart { turn: t, step } if *t == turn => Some(*step),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}
