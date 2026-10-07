//! 读侧**领域**：列表、按名解析、校准信息。

use rusqlite::params;

use super::types::DomainRow;
use super::StateDb;

impl StateDb {
    /// 全部领域（按创建时间倒序；领域选择器用）。
    pub fn list_domains(&self) -> Result<Vec<DomainRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, calibration_json, created_at FROM domain
                 ORDER BY created_at DESC, id DESC",
            )
            .map_err(|e| format!("准备领域列表失败: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DomainRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    calibration_json: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .map_err(|e| format!("领域列表查询失败: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("领域列表读取失败: {e}"))
    }

    /// 最近一次登记领域的行 id。
    pub fn latest_domain_id(&self) -> Result<Option<String>, String> {
        self.scalar_domain(
            "SELECT id FROM domain ORDER BY created_at DESC, id DESC LIMIT 1",
            None,
        )
    }

    /// 按领域名查最近一次登记的行 id（同名多跑时取最新）。
    pub fn find_domain_id(&self, name: &str) -> Result<Option<String>, String> {
        self.scalar_domain(
            "SELECT id FROM domain WHERE name = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
            Some(name),
        )
    }

    /// 领域名 → 行 id；`name` 为 None 时取最近一次登记的领域。
    pub fn resolve_domain_id(&self, name: Option<&str>) -> Result<Option<String>, String> {
        match name {
            Some(n) => self.find_domain_id(n),
            None => self.latest_domain_id(),
        }
    }

    /// 领域名 + 校准 JSON（报告用）。
    pub fn domain_info(&self, domain_id: &str) -> Result<Option<(String, String)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, calibration_json FROM domain WHERE id = ?1")
            .map_err(|e| format!("准备领域查询失败: {e}"))?;
        let mut rows = stmt
            .query(params![domain_id])
            .map_err(|e| format!("领域查询失败: {e}"))?;
        match rows.next().map_err(|e| format!("领域读取失败: {e}"))? {
            Some(r) => Ok(Some((
                r.get(0).map_err(|e| format!("领域列读取失败: {e}"))?,
                r.get(1).map_err(|e| format!("校准列读取失败: {e}"))?,
            ))),
            None => Ok(None),
        }
    }

    /// 单值查询（领域 id 解析共用）。
    fn scalar_domain(&self, sql: &str, name: Option<&str>) -> Result<Option<String>, String> {
        let mut stmt = self
            .conn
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
