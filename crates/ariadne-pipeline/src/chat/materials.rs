//! 本节材料：把 `node_source` 的材料锚点渲染成教学段。
//!
//! 只做渲染，不读文件——读文件是 agent 的 fs 工具（线② 的课程目录工具面）。
//! 这里给出「哪份材料、哪一段、在哪个路径」，agent 据此 `search_text` + `read_file`。

use crate::db::MaterialRow;
use crate::run::CoursePaths;

/// 一份材料的可读路径（相对 fs 根）。
///
/// 优先级：用户资料的正文路径 → 网页抓取落盘（`sources/<content_hash>.md`）→ 无。
/// 只有 URL 没有本地正文的来源返回 `None`（agent 需要联网工具才能读）。
pub fn read_path(material: &MaterialRow, paths: &CoursePaths) -> Option<String> {
    if let Some(path) = material.path.as_deref().filter(|p| !p.trim().is_empty()) {
        return Some(paths.material_path(path));
    }
    if let Some(hash) = material
        .content_hash
        .as_deref()
        .filter(|h| !h.trim().is_empty())
    {
        return Some(paths.material_path(&format!("sources/{hash}.md")));
    }
    None
}

/// 渲染 `## 本节材料` 段（空清单给一句实话，不假装有材料）。
pub fn section(materials: &[MaterialRow], paths: &CoursePaths) -> String {
    let mut text = String::from("## 本节材料\n");
    if materials.is_empty() {
        text.push_str("（本节没有登记材料；按规格讲，拿不准的标推断）\n");
        return text;
    }
    for material in materials {
        let locator = material.locator.as_deref().unwrap_or("未标定位");
        text.push_str(&format!(
            "- 《{}》{locator} · 依据：{}",
            material.title, material.grade
        ));
        match read_path(material, paths) {
            Some(path) => text.push_str(&format!(" · 读取：{path}\n")),
            None => {
                if let Some(url) = &material.url {
                    text.push_str(&format!(" · 网址：{url}（本地无正文）\n"));
                } else {
                    text.push_str(" · 读取路径未登记\n");
                }
            }
        }
    }
    text.push_str(
        "\n读法：先用 search_text 找定位（章/节标题或关键词），再用 read_file 读那一段；\
         材料里没有的细节不要编。\n",
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn paths() -> CoursePaths {
        CoursePaths {
            fs_root: PathBuf::from("/course"),
            research: PathBuf::from("/course/.ariadne/research-xv6"),
        }
    }

    fn material(path: Option<&str>, hash: Option<&str>, url: Option<&str>) -> MaterialRow {
        MaterialRow {
            source_id: "src_1".into(),
            title: "xv6 book".into(),
            grade: "锚定".into(),
            url: url.map(str::to_string),
            path: path.map(str::to_string),
            locator: Some("第 3 章".into()),
            content_hash: hash.map(str::to_string),
            snippet: None,
        }
    }

    #[test]
    fn renders_the_local_material_path() {
        let text = section(
            &[material(
                Some("references/01-xv6-book.md"),
                Some("abc"),
                None,
            )],
            &paths(),
        );
        assert!(text.contains("《xv6 book》第 3 章"));
        assert!(text.contains("读取：.ariadne/research-xv6/references/01-xv6-book.md"));
        assert!(text.contains("search_text"));
    }

    #[test]
    fn falls_back_to_the_fetched_source_spill_file() {
        let text = section(&[material(None, Some("deadbeef"), None)], &paths());
        assert!(text.contains("读取：.ariadne/research-xv6/sources/deadbeef.md"));
    }

    #[test]
    fn a_url_without_local_text_is_shown_as_a_url() {
        let text = section(
            &[material(None, None, Some("https://example.com/ch3"))],
            &paths(),
        );
        assert!(text.contains("网址：https://example.com/ch3"));
        assert!(text.contains("本地无正文"));
    }

    #[test]
    fn empty_materials_are_admitted_not_faked() {
        let text = section(&[], &paths());
        assert!(text.contains("本节没有登记材料"));
    }

    #[test]
    fn read_path_prefers_user_material_over_web_spill() {
        let m = material(Some("references/book.md"), Some("abc"), None);
        assert_eq!(
            read_path(&m, &paths()).as_deref(),
            Some(".ariadne/research-xv6/references/book.md")
        );
    }

    #[test]
    fn paths_without_a_course_dir_are_unchanged() {
        let flat = CoursePaths {
            fs_root: PathBuf::from("/data/research-xv6"),
            research: PathBuf::from("/data/research-xv6"),
        };
        let m = material(Some("references/book.md"), None, None);
        assert_eq!(read_path(&m, &flat).as_deref(), Some("references/book.md"));
        // 让 Path 的未使用导入不告警（测试里只用到构造）。
        let _ = Path::new("/data");
    }
}
