//! 材料正文的本地路径规则：教学段、检查段与交付面（资料面板）共用一条优先级。
//!
//! 用户提供的资料把正文落在 `source.path`；网页抓取把正文落在研究资料工作区的
//! `sources/<内容指纹>.md`（完整 16 位；文件名规则由 [`spill_file_name`] 单点给出，
//! 与抓取工具落盘时用的是同一个函数）。这里只回答「相对工作区哪条路径可读」，
//! 换算成 fs 根下的路径由 `CoursePaths::material_path` 做（课程目录模式要补前缀）。

use ariadne_agent::domain::spill_file_name;

use super::types::MaterialRow;

impl MaterialRow {
    /// 本地正文的相对路径（相对研究资料工作区）。
    ///
    /// 优先级：用户资料正文路径 → 网页抓取落盘 → 无。
    /// 只有网址、没抓过正文的来源返回 `None`（要联网才能读）。
    pub fn local_rel_path(&self) -> Option<String> {
        if let Some(path) = self.path.as_deref().filter(|path| !path.trim().is_empty()) {
            return Some(path.to_string());
        }
        self.content_hash
            .as_deref()
            .filter(|hash| !hash.trim().is_empty())
            .map(|hash| format!("sources/{}", spill_file_name(hash)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(path: Option<&str>, hash: Option<&str>) -> MaterialRow {
        MaterialRow {
            source_id: "src_1".into(),
            title: "xv6 book".into(),
            grade: "锚定".into(),
            url: None,
            path: path.map(str::to_string),
            locator: None,
            content_hash: hash.map(str::to_string),
            snippet: None,
        }
    }

    #[test]
    fn user_material_path_wins_over_the_fetched_spill() {
        assert_eq!(
            material(Some("references/01-book.md"), Some("abc"))
                .local_rel_path()
                .as_deref(),
            Some("references/01-book.md")
        );
    }

    #[test]
    fn fetched_web_source_falls_back_to_the_spill_file() {
        assert_eq!(
            material(None, Some("deadbeef")).local_rel_path().as_deref(),
            Some("sources/deadbeef.md")
        );
    }

    /// 回读路径与落盘文件名同一规则：完整 16 位指纹。
    /// 曾经两边各写一遍（落盘截断、回读不截断），教学段给出的路径打不开。
    #[test]
    fn fetched_source_path_matches_the_spill_file_name() {
        assert_eq!(
            material(None, Some("67c75d080c183aa4"))
                .local_rel_path()
                .as_deref(),
            Some("sources/67c75d080c183aa4.md")
        );
    }

    #[test]
    fn url_only_source_has_no_local_text() {
        assert_eq!(material(None, None).local_rel_path(), None);
    }

    #[test]
    fn blank_values_are_treated_as_missing() {
        assert_eq!(material(Some("  "), Some(" ")).local_rel_path(), None);
    }
}
