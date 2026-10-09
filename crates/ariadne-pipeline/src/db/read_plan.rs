//! 研究计划的读侧：活跃计划、步骤列表、第一个未完成 step、未覆盖清单。
//!
//! 「取第一个未完成 step」是断点续跑的**唯一路由**（幂等：跑到哪算哪，
//! 重跑不重做已完成步）。

use rusqlite::params;

use super::types::{PlanSummary, ResearchPlanRow, ResearchStepRow};
use super::StateDb;

impl StateDb {
    /// 领域的最新一份计划。
    pub fn active_plan(&self, domain_id: &str) -> Result<Option<ResearchPlanRow>, String> {
        self.latest_plan_row(domain_id)
    }

    /// 计划的全部步骤（按 seq）。
    pub fn list_steps(&self, plan_id: &str) -> Result<Vec<ResearchStepRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, plan_id, seq, question, search_hint, status, execution_res,
                        created_at, updated_at
                 FROM research_step WHERE plan_id = ?1 ORDER BY seq",
            )
            .map_err(|e| format!("准备步骤列表失败: {e}"))?;
        let rows = stmt
            .query_map(params![plan_id], |r| {
                Ok(ResearchStepRow {
                    id: r.get(0)?,
                    plan_id: r.get(1)?,
                    seq: r.get(2)?,
                    question: r.get(3)?,
                    search_hint: r.get(4)?,
                    status: r.get(5)?,
                    execution_res: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })
            .map_err(|e| format!("步骤列表查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("步骤列表读取失败: {e}"))
    }

    /// 第一个未完成（`pending` / `running`）的步骤——续跑路由。
    pub fn first_unfinished_step(&self, plan_id: &str) -> Result<Option<ResearchStepRow>, String> {
        Ok(self
            .list_steps(plan_id)?
            .into_iter()
            .find(|step| step.status == "pending" || step.status == "running"))
    }

    /// 未覆盖清单：非 `completed` 的步骤（`blocked` / `pending` / `running`）。
    ///
    /// 预算熔断与中途收束都要交付「部分框架 + 未覆盖区域」——这就是那份区域。
    pub fn uncovered_steps(&self, plan_id: &str) -> Result<Vec<ResearchStepRow>, String> {
        Ok(self
            .list_steps(plan_id)?
            .into_iter()
            .filter(|step| step.status != "completed")
            .collect())
    }

    /// 单步状态（编排层的进度保障用）。
    pub fn step_status(&self, step_id: &str) -> Result<Option<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT status FROM research_step WHERE id = ?1")
            .map_err(|e| format!("准备步骤状态查询失败: {e}"))?;
        let mut rows = stmt
            .query(params![step_id])
            .map_err(|e| format!("步骤状态查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("步骤状态读取失败: {e}"))? {
            Some(r) => Ok(Some(r.get(0).map_err(|e| format!("状态列读取失败: {e}"))?)),
            None => Ok(None),
        }
    }

    /// 领域最新计划的执行概览（收尾报告用）。
    pub fn plan_summary(&self, domain_id: &str) -> Result<Option<PlanSummary>, String> {
        let Some(plan) = self.active_plan(domain_id)? else {
            return Ok(None);
        };
        let steps = self.list_steps(&plan.id)?;
        let mut summary = PlanSummary {
            total: steps.len() as i64,
            ..Default::default()
        };
        for step in &steps {
            match step.status.as_str() {
                "completed" => summary.completed += 1,
                "blocked" => summary.blocked += 1,
                _ => summary.uncovered += 1,
            }
        }
        Ok(Some(summary))
    }
}
