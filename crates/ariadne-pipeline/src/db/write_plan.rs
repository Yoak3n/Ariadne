//! 研究计划落库（P2 计划即状态）：计划 + 步骤四态。
//!
//! 编排层在计划阶段一轮结束后 flush（工具只收集，不摸库）；执行阶段逐 step 改状态。

use rusqlite::params;

use super::types::{PlanInsert, ResearchPlanRow};
use super::util::{new_id, now_iso};
use super::StateDb;

impl StateDb {
    /// 落一份计划（含全部步骤，均 `pending`）；返回计划行 id。
    ///
    /// 同一领域允许多份计划（重新规划不覆盖历史）；执行取最新一份
    /// （[`StateDb::active_plan`]）。步骤按数组序标 `seq`（1 起）。
    pub fn insert_plan_with_steps(
        &self,
        domain_id: &str,
        steps: &[(String, Option<String>)],
    ) -> Result<PlanInsert, String> {
        let now = now_iso();
        let plan_id = new_id("pln");
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("开启计划事务失败: {e}"))?;
        tx.execute(
            "INSERT INTO research_plan (id, domain_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)",
            params![plan_id, domain_id, now],
        )
        .map_err(|e| format!("写 research_plan 失败: {e}"))?;
        for (index, (question, hint)) in steps.iter().enumerate() {
            tx.execute(
                "INSERT INTO research_step
                     (id, plan_id, domain_id, seq, question, search_hint, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?7)",
                params![
                    new_id("stp"),
                    plan_id,
                    domain_id,
                    index as i64 + 1,
                    question,
                    hint,
                    now
                ],
            )
            .map_err(|e| format!("写 research_step 失败（第 {} 条）: {e}", index + 1))?;
        }
        tx.commit().map_err(|e| format!("计划提交失败: {e}"))?;
        Ok(PlanInsert {
            plan_id,
            step_count: steps.len(),
        })
    }

    /// 标记一步为 `running`（崩溃后重跑时它是「未完成」，会被重新拾起）。
    pub fn mark_step_running(&self, step_id: &str) -> Result<bool, String> {
        self.update_step_status(step_id, "running", None)
    }

    /// 收尾一步（`completed` / `blocked`，写执行结果摘要）；未知 id → `Ok(false)`。
    pub fn close_step(
        &self,
        step_id: &str,
        status: &str,
        execution_res: &str,
    ) -> Result<bool, String> {
        self.update_step_status(step_id, status, Some(execution_res))
    }

    fn update_step_status(
        &self,
        step_id: &str,
        status: &str,
        execution_res: Option<&str>,
    ) -> Result<bool, String> {
        let changed = self
            .conn
            .execute(
                "UPDATE research_step
                 SET status = ?2, execution_res = COALESCE(?3, execution_res), updated_at = ?4
                 WHERE id = ?1",
                params![step_id, status, execution_res, now_iso()],
            )
            .map_err(|e| format!("更新 research_step 失败（{step_id}）: {e}"))?;
        Ok(changed > 0)
    }

    /// 把计划里所有未完成步骤（`pending` / `running`）一次性记为 `blocked`
    /// （预算熔断等中途收束；已有执行结果的不覆盖）。返回改动行数。
    pub fn block_unfinished_steps(&self, plan_id: &str, reason: &str) -> Result<usize, String> {
        let changed = self
            .conn
            .execute(
                "UPDATE research_step
                 SET status = 'blocked', execution_res = COALESCE(execution_res, ?2), updated_at = ?3
                 WHERE plan_id = ?1 AND status IN ('pending','running')",
                params![plan_id, reason, now_iso()],
            )
            .map_err(|e| format!("批量收束 research_step 失败: {e}"))?;
        Ok(changed)
    }

    /// 续跑：把「预算熔断」造成的 `blocked` step 重新拾起（状态回 `pending`）。
    ///
    /// `blocked` 的语义是「这一步没跑完、被预算暂停」，不是「已完成」，也不是
    /// 「要重置重跑」。续跑时只重试预算熔断这一类；没有检索后端等非预算原因的
    /// `blocked` 不动，避免每次续跑都撞同一堵墙。返回重新拾起的步数。
    pub fn reopen_budget_blocked_steps(&self, plan_id: &str) -> Result<usize, String> {
        let changed = self
            .conn
            .execute(
                "UPDATE research_step
                 SET status = 'pending',
                     execution_res = '续跑：上次预算熔断，重新拾起',
                     updated_at = ?2
                 WHERE plan_id = ?1 AND status = 'blocked'
                   AND execution_res LIKE '预算熔断%'",
                params![plan_id, now_iso()],
            )
            .map_err(|e| format!("重新拾起 blocked step 失败: {e}"))?;
        Ok(changed)
    }

    /// 最新一份计划（按创建时间倒序；同领域「重新规划」时取新）。
    pub(super) fn latest_plan_row(
        &self,
        domain_id: &str,
    ) -> Result<Option<ResearchPlanRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, domain_id, created_at FROM research_plan
                 WHERE domain_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
            )
            .map_err(|e| format!("准备计划查询失败: {e}"))?;
        let mut rows = stmt
            .query(params![domain_id])
            .map_err(|e| format!("计划查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("计划读取失败: {e}"))? {
            Some(r) => Ok(Some(ResearchPlanRow {
                id: r.get(0).map_err(|e| format!("计划列读取失败: {e}"))?,
                domain_id: r.get(1).map_err(|e| format!("计划列读取失败: {e}"))?,
                created_at: r.get(2).map_err(|e| format!("计划列读取失败: {e}"))?,
            })),
            None => Ok(None),
        }
    }
}
