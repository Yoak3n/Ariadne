//! 用户提供参考资料的来源行：落库、复用与校验白名单。
//!
//! 与抓取台账共用 `source` 表：`imported_by = 'user'`、`fetched_at` 在抽取落地时
//! 盖章（材料已在本地读入，不需要联网），`content_hash` 是抽取正文的指纹——
//! 证据门槛据此把「用户资料」与 `fetch_source` 真抓过的网页同等视为可核验来源。

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};

use super::util::{new_id, now_iso};
use super::StateDb;

/// 一条用户资料的落库输入（不含行 id / 时间戳）。
#[derive(Debug, Clone)]
pub struct UserSource {
    /// 用户看到的标题（原文件名 / 网页标题）。
    pub title: String,
    /// 原始 URL（网页 / 在线资料才有）。
    pub url: Option<String>,
    /// 抽取正文在 research 工作区里的路径（如 `references/01-教材.md`）。
    pub path: Option<String>,
    /// 抽取正文的内容指纹。
    pub content_hash: String,
    /// 正文开头片段（人工眼验用）。
    pub snippet: String,
}

impl StateDb {
    /// 幂等写入用户资料行：同域同指纹已有行则跳过；返回新写入条数。
    ///
    /// 用户资料是**最高一档依据**（core 提示词：锚定 = 用户提供材料），所以种子行
    /// 的等级记【锚定】、`fetched_at` 在落地时就有值——分章规格阶段据此把它算作可引用来源。
    pub fn persist_user_sources(
        &self,
        domain_id: &str,
        sources: &[UserSource],
    ) -> Result<usize, String> {
        let now = now_iso();
        let mut written = 0usize;
        for source in sources {
            let hash = source.content_hash.trim().to_ascii_lowercase();
            let exists: bool = super::state::conn(self)
                .query_row(
                    "SELECT EXISTS(
                         SELECT 1 FROM source
                         WHERE domain_id = ?1 AND imported_by = 'user' AND content_hash = ?2
                     )",
                    params![domain_id, hash],
                    |row| row.get(0),
                )
                .map_err(|error| format!("查重用户资料失败: {error}"))?;
            if exists {
                continue;
            }
            super::state::conn(self)
                .execute(
                    "INSERT INTO source (id, domain_id, grade, title, url, path, fingerprint,
                                         imported_by, created_at, fetched_at, content_hash, snippet)
                     VALUES (?1, ?2, '锚定', ?3, ?4, ?5, ?6, 'user', ?7, ?7, ?6, ?8)",
                    params![
                        new_id("src"),
                        domain_id,
                        source.title,
                        source.url,
                        source.path,
                        hash,
                        now,
                        source.snippet
                    ],
                )
                .map_err(|error| format!("写用户资料失败({}): {error}", source.title))?;
            written += 1;
        }
        Ok(written)
    }

    /// 本域可核验的用户资料指纹（证据门槛白名单）。
    pub fn user_source_hashes(&self, domain_id: &str) -> Result<HashSet<String>, String> {
        let mut stmt = super::state::conn(self)
            .prepare(
                "SELECT content_hash FROM source
                 WHERE domain_id = ?1 AND imported_by = 'user' AND content_hash IS NOT NULL",
            )
            .map_err(|error| format!("准备用户资料查询失败: {error}"))?;
        let rows = stmt
            .query_map(params![domain_id], |row| row.get::<_, String>(0))
            .map_err(|error| format!("用户资料查询失败: {error}"))?;
        let mut hashes = HashSet::new();
        for row in rows {
            hashes.insert(row.map_err(|error| format!("用户资料读取失败: {error}"))?);
        }
        Ok(hashes)
    }
}

/// 按内容指纹找本域已有的用户资料行（构建落来源时复用，避免同一份材料重复出行）。
pub fn find_user_source(
    conn: &Connection,
    domain_id: &str,
    fingerprint: &str,
) -> Result<Option<String>, String> {
    let hash = fingerprint.trim().to_ascii_lowercase();
    conn.query_row(
        "SELECT id FROM source
         WHERE domain_id = ?1 AND imported_by = 'user' AND content_hash = ?2
         LIMIT 1",
        params![domain_id, hash],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| format!("查用户资料来源失败: {error}"))
}

/// 按 URL 找本域已有且**已真抓过**的来源行（用户提供的网页资料在摄取时就抓过）。
pub fn find_fetched_source_by_url(
    conn: &Connection,
    domain_id: &str,
    url: &str,
) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT id FROM source
         WHERE domain_id = ?1 AND url = ?2 AND fetched_at IS NOT NULL
         LIMIT 1",
        params![domain_id, url],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| format!("查已抓来源失败: {error}"))
}
