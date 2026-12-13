//! 读侧**领域**：列表、按名解析。

use rusqlite::{params, OptionalExtension};

use super::types::DomainRow;
use super::StateDb;

/// 领域行映射（`list_domains` 与 `domain_row` 共用）。
fn row_to_domain(r: &rusqlite::Row<'_>) -> rusqlite::Result<DomainRow> {
    Ok(DomainRow {
        id: r.get(0)?,
        name: r.get(1)?,
        title: r.get(2)?,
        course_dir: r.get(3)?,
        created_at: r.get(4)?,
    })
}

impl StateDb {
    /// 全部领域（按创建时间倒序；领域选择器用）。
    pub fn list_domains(&self) -> Result<Vec<DomainRow>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT id, name, COALESCE(title, name) AS title, course_dir, created_at
                 FROM domain ORDER BY created_at DESC, id DESC",
            )
            .map_err(|e| format!("准备领域列表失败: {e}"))?;
        let rows = stmt
            .query_map([], row_to_domain)
            .map_err(|e| format!("领域列表查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("领域列表读取失败: {e}"))
    }

    /// 按行 id 取领域（删除前解析 `name` / `course_dir` 用）。
    pub fn domain_row(&self, domain_id: &str) -> Result<Option<DomainRow>, String> {
        super::state::conn(self)
            .query_row(
                "SELECT id, name, COALESCE(title, name) AS title, course_dir, created_at
                 FROM domain WHERE id = ?1",
                params![domain_id],
                row_to_domain,
            )
            .optional()
            .map_err(|e| format!("查领域行失败: {e}"))
    }

    /// 最近一次登记领域的行 id。
    pub fn latest_domain_id(&self) -> Result<Option<String>, String> {
        self.scalar_domain(
            "SELECT id FROM domain ORDER BY created_at DESC, id DESC LIMIT 1",
            None,
        )
    }

    /// 按需求名查最近一次登记的行 id（续跑路由用；同名多跑时取最新）。
    pub fn find_domain_id(&self, name: &str) -> Result<Option<String>, String> {
        self.scalar_domain(
            "SELECT id FROM domain WHERE name = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
            Some(name),
        )
    }

    /// 需求名或课程名 → 行 id（CLI 的 chat / check 等可用短课程名定位）；
    /// `name` 为 None 时取最近一次登记的领域。
    pub fn resolve_domain_id(&self, name: Option<&str>) -> Result<Option<String>, String> {
        match name {
            Some(n) => self.scalar_domain(
                "SELECT id FROM domain
                 WHERE name = ?1 OR title = ?1
                 ORDER BY created_at DESC, id DESC LIMIT 1",
                Some(n),
            ),
            None => self.latest_domain_id(),
        }
    }

    /// 领域显示名（报告 / 快照 / 教学摘要用）：优先 agent 推断的课程名，老库回落需求。
    pub fn domain_name(&self, domain_id: &str) -> Result<Option<String>, String> {
        let mut stmt = super::state::conn(self)
            .prepare("SELECT COALESCE(title, name) FROM domain WHERE id = ?1")
            .map_err(|e| format!("准备领域查询失败: {e}"))?;
        let mut rows = stmt
            .query(params![domain_id])
            .map_err(|e| format!("领域查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("领域读取失败: {e}"))? {
            Some(r) => Ok(Some(r.get(0).map_err(|e| format!("领域列读取失败: {e}"))?)),
            None => Ok(None),
        }
    }

    /// 课程目录（源码 / 实验用；没有则 None）。
    pub fn domain_course_dir(&self, domain_id: &str) -> Result<Option<String>, String> {
        super::state::conn(self)
            .query_row(
                "SELECT course_dir FROM domain WHERE id = ?1",
                params![domain_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("查课程目录失败: {e}"))
            .map(|v| v.flatten())
    }

    /// 是否已有 agent 推断的课程名（续跑时决定要不要补跑消歧）。
    pub fn domain_has_title(&self, domain_id: &str) -> Result<bool, String> {
        super::state::conn(self)
            .query_row(
                "SELECT EXISTS(
                     SELECT 1 FROM domain
                     WHERE id = ?1 AND title IS NOT NULL AND trim(title) <> ''
                 )",
                params![domain_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("查课程名失败: {e}"))
    }

    /// 单值查询（领域 id 解析共用）。
    fn scalar_domain(&self, sql: &str, name: Option<&str>) -> Result<Option<String>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(sql)
            .map_err(|e| format!("准备领域查询失败: {e}"))?;
        let mut rows = match name {
            Some(n) => stmt.query(params![n]),
            None => stmt.query([]),
        }
        .map_err(|e| format!("领域查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("领域读取失败: {e}"))? {
            Some(r) => Ok(Some(r.get(0).map_err(|e| format!("领域列读取失败: {e}"))?)),
            None => Ok(None),
        }
    }
}
