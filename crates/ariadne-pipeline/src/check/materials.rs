//! 线③ 的「本节材料」：把目标概念（含直接部件）的材料锚点与验收点渲染成检查段。
//!
//! 检查 agent 拿到的是**位置**（标题 / locator / 读取路径），不是整本书；
//! 它用只读文件工具 `search_text` + `read_file` 去读原文，再对着原文判复述。
//! 材料的正文路径与教学线同源：`source.path`（相对 research 工作区）或
//! 网页抓取落盘的 `sources/<content_hash>.md`。

use crate::db::{ChapterSpecRow, MaterialRow, StateDb};
use crate::run::CoursePaths;

use super::neighborhood::Neighborhood;

/// 一次检查的材料上下文。
pub(super) struct MaterialContext {
    /// 目标 + 直接部件挂的材料锚点（已按 source/locator 去重）。
    pub(super) rows: Vec<MaterialRow>,
    /// 目标节点的分章规格（验收点只是索引，不是原文）。
    pub(super) spec: Option<ChapterSpecRow>,
}

/// 收集目标与直接部件的材料锚点 + 目标规格。
pub(super) fn build(
    db: &StateDb,
    domain_id: &str,
    hood: &Neighborhood,
) -> Result<MaterialContext, String> {
    let mut rows = db.materials_of_node(&hood.target.id)?;
    for part in &hood.parts {
        rows.extend(db.materials_of_node(&part.id)?);
    }
    let mut seen = std::collections::HashSet::new();
    rows.retain(|row| seen.insert((row.source_id.clone(), row.locator.clone())));
    let spec = db
        .list_chapter_specs(domain_id)?
        .into_iter()
        .find(|spec| spec.node_id == hood.target.id);
    Ok(MaterialContext { rows, spec })
}

impl MaterialContext {
    /// 渲染成 system 段（材料位置 + 验收点索引 + 判定纪律）。
    pub(super) fn render(&self, paths: &CoursePaths) -> String {
        let mut text = String::from("# 本节材料\n");
        if self.rows.is_empty() {
            text.push_str(
                "（本节没有登记材料；按概念邻域判。拿不准的点写进 advice，别硬判没讲到。）\n",
            );
        } else {
            text.push_str("## 材料位置（先读原文，再判复述）\n");
            for row in &self.rows {
                let locator = row.locator.as_deref().unwrap_or("未标定位");
                text.push_str(&format!("- 《{}》{locator}", row.title));
                match read_path(row, paths) {
                    Some(path) => text.push_str(&format!(" · 读取：{path}\n")),
                    None => {
                        if let Some(url) = &row.url {
                            text.push_str(&format!(" · 网址：{url}（本地无正文）\n"));
                        } else {
                            text.push_str(" · 读取路径未登记\n");
                        }
                    }
                }
            }
        }

        if let Some(spec) = &self.spec {
            if !spec.acceptance.is_empty() {
                text.push_str("\n## 本节验收点（索引，不是原文；以材料原文为准）\n");
                for item in &spec.acceptance {
                    text.push_str(&format!("- {item}\n"));
                }
            }
        }

        text.push_str(
            "\n## 判定纪律\n\
             先读材料原文，再逐条比对用户的复述。材料里讲到、用户没讲到的关键点，写进 \
             `wrong[].point` 并注明材料位置（如「xv6 book 第 3 章」）；`covered` / `missing` \
             仍只收概念邻域里的节点原名。**仍然只比对、不补课。**\n",
        );
        text
    }
}

/// 材料正文在 fs 根下的可读路径（与教学线同一约定）。
fn read_path(material: &MaterialRow, paths: &CoursePaths) -> Option<String> {
    if let Some(path) = material
        .path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
    {
        return Some(paths.material_path(path));
    }
    if let Some(hash) = material
        .content_hash
        .as_deref()
        .filter(|hash| !hash.trim().is_empty())
    {
        return Some(paths.material_path(&format!("sources/{hash}.md")));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::UserSource;
    use crate::graph::GraphSpec;

    fn fixture() -> (StateDb, String) {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("xv6").unwrap();
        db.persist_user_sources(
            &domain_id,
            &[UserSource {
                title: "xv6 book".into(),
                url: None,
                path: Some("references/01-xv6-book.md".into()),
                content_hash: "abc123".into(),
                snippet: "第 3 章".into(),
            }],
        )
        .unwrap();
        let spec: GraphSpec = serde_json::from_str(
            r#"{"nodes":[
                 {"id":"R","label":"根","depth":1,"evidence":"属推断待验"},
                 {"id":"A","label":"进程","parent":"R","depth":2,"evidence":"锚定依据",
                  "sources":[{"id":"S1","locator":"第 3 章"}]},
                 {"id":"A1","label":"调度","parent":"A","depth":3,"evidence":"属推断待验",
                  "sources":[{"id":"S1","locator":"第 7 章"}]}],
               "edges":[],
               "sources":[{"id":"S1","title":"xv6 book","grade":"锚定","fingerprint":"abc123"}]}"#,
        )
        .unwrap();
        db.insert_graph(&domain_id, &spec, "gen").unwrap();
        (db, domain_id)
    }

    fn hood(db: &StateDb, domain_id: &str) -> Neighborhood {
        let snap = db.snapshot(domain_id).unwrap();
        let target = snap.nodes.iter().find(|node| node.label == "进程").unwrap();
        super::super::neighborhood::build(&snap, &target.id).unwrap()
    }

    #[test]
    fn build_collects_target_and_parts_materials() {
        let (db, domain_id) = fixture();
        let ctx = build(&db, &domain_id, &hood(&db, &domain_id)).unwrap();
        let locators: Vec<_> = ctx
            .rows
            .iter()
            .filter_map(|row| row.locator.as_deref())
            .collect();
        assert!(locators.contains(&"第 3 章"));
        assert!(
            locators.contains(&"第 7 章"),
            "直接部件的材料也要收：{locators:?}"
        );
    }

    #[test]
    fn render_shows_paths_and_the_no_teaching_discipline() {
        let (db, domain_id) = fixture();
        let ctx = build(&db, &domain_id, &hood(&db, &domain_id)).unwrap();
        let paths = CoursePaths {
            fs_root: std::path::PathBuf::from("/course"),
            research: std::path::PathBuf::from("/course/.ariadne/research-xv6"),
        };
        let text = ctx.render(&paths);
        assert!(text.contains("《xv6 book》第 3 章"));
        assert!(text.contains(".ariadne/research-xv6/references/01-xv6-book.md"));
        assert!(text.contains("wrong[].point"));
        assert!(text.contains("不补课"));
    }

    #[test]
    fn empty_materials_are_admitted() {
        let ctx = MaterialContext {
            rows: Vec::new(),
            spec: None,
        };
        let paths = CoursePaths {
            fs_root: std::path::PathBuf::from("/tmp"),
            research: std::path::PathBuf::from("/tmp"),
        };
        assert!(ctx.render(&paths).contains("没有登记材料"));
    }
}
