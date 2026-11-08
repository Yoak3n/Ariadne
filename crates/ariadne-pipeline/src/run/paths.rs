//! 课程目录与材料工作区的路径解析（纯函数，可单测）。
//!
//! 一个课程有两种文件根：
//! - **课程目录**（用户选，源码 / 实验用）——agent 的 fs/shell 工具以它为根；
//! - **研究资料工作区**（`references/` 与 `sources/` 的父目录）——材料正文在这里。
//!
//! 有课程目录时，研究资料工作区放在 `<course_dir>/.ariadne/research-<slug>`，
//! 这样 fs 工具只有一个根，agent 能同时读到源码与材料；没有课程目录时两者合一，
//! 沿用原来的 `<base>/research-<slug>`。

use std::path::{Path, PathBuf};

use super::slug::slugify_domain;

/// 一次课程运行的路径视图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoursePaths {
    /// agent 文件 / 命令工具的根（课程目录；没有课程目录时就是研究资料工作区）。
    pub fs_root: PathBuf,
    /// 研究资料工作区（`references/` 与 `sources/` 的父目录）。
    pub research: PathBuf,
}

/// 按「基础目录 + 课程需求 + 可选课程目录」解析路径。
///
/// `base` 在桌面端是应用数据目录，CLI 是 `runs`；`course_dir` 为空时退回旧布局。
pub fn resolve(base: &Path, domain: &str, course_dir: Option<&Path>) -> CoursePaths {
    let slug = slugify_domain(domain);
    let research = match course_dir {
        Some(dir) => dir.join(".ariadne").join(format!("research-{slug}")),
        None => base.join(format!("research-{slug}")),
    };
    let fs_root = match course_dir {
        Some(dir) => dir.to_path_buf(),
        None => research.clone(),
    };
    CoursePaths { fs_root, research }
}

/// 阶段会话目录：`<base>/sessions/<slug>/`（研究线一阶段一会话）。
///
/// 创建（[`crate::research::stage_agent`]）与删除（课程级清理）共用这一条规则，
/// 免得两边各写一遍路径、删的时候漏掉。
pub fn sessions_dir(base: &Path, slug: &str) -> PathBuf {
    base.join("sessions").join(slug)
}

/// 同上，但收用户需求原文：内部走 [`slugify_domain`]。
pub fn course_sessions_dir(base: &Path, domain: &str) -> PathBuf {
    sessions_dir(base, &slugify_domain(domain))
}

impl CoursePaths {
    /// 材料正文在 fs 根下的相对路径（提示词里给 agent 读的路径）。
    ///
    /// `source_path` 是相对研究资料工作区的路径（`source.path` 的约定）。
    /// 两者合一时原样返回；课程目录模式下补上 `.ariadne/research-<slug>/` 前缀。
    pub fn material_path(&self, source_path: &str) -> String {
        match self.research.strip_prefix(&self.fs_root) {
            Ok(rel) if !rel.as_os_str().is_empty() => {
                rel.join(source_path).to_string_lossy().replace('\\', "/")
            }
            _ => source_path.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_course_dir_fs_root_is_the_research_workspace() {
        let paths = resolve(Path::new("/data"), "xv6 操作系统", None);
        assert_eq!(paths.research, Path::new("/data/research-xv6-操作系统"));
        assert_eq!(paths.fs_root, paths.research, "没有课程目录时两者合一");
        assert_eq!(
            paths.material_path("references/01-book.md"),
            "references/01-book.md"
        );
    }

    #[test]
    fn with_course_dir_puts_research_under_dot_ariadne() {
        let paths = resolve(
            Path::new("/data"),
            "xv6 操作系统",
            Some(Path::new("/home/me/xv6")),
        );
        assert_eq!(paths.fs_root, Path::new("/home/me/xv6"));
        assert_eq!(
            paths.research,
            Path::new("/home/me/xv6/.ariadne/research-xv6-操作系统")
        );
        assert_eq!(
            paths.material_path("references/01-book.md"),
            ".ariadne/research-xv6-操作系统/references/01-book.md",
            "材料路径要相对 fs 根，agent 才能直接 read_file"
        );
    }

    #[test]
    fn material_path_is_stable_for_already_relative_paths() {
        let paths = resolve(Path::new("."), "Python", None);
        assert_eq!(paths.material_path("sources/abc.md"), "sources/abc.md");
    }

    #[test]
    fn stage_sessions_live_under_sessions_slug() {
        assert_eq!(
            sessions_dir(Path::new("/data"), "xv6-内核"),
            Path::new("/data/sessions/xv6-内核")
        );
        assert_eq!(
            course_sessions_dir(Path::new("/data"), "xv6 操作系统"),
            Path::new("/data/sessions/xv6-操作系统"),
            "课程入口先 slug，再拼 sessions/"
        );
    }
}
