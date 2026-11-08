//! 数据目录与学习状态库路径。

use std::path::{Path, PathBuf};

use ariadne_pipeline::run::{course_sessions_dir, slugify_domain};

/// 应用数据目录（与日志目录同源：`<data_dir>/ariadne`）。
pub fn app_data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("ariadne")
}

/// 指定根目录下的学习状态库路径：`<base>/state.db`。
///
/// 收 `&Path` 而不是自己去摸数据目录——测试可直接喂临时目录。
pub fn state_db_path_at(base: &Path) -> PathBuf {
    base.join("state.db")
}

/// 默认学习状态库路径（应用数据目录下）。
pub fn state_db_path() -> PathBuf {
    state_db_path_at(&app_data_dir())
}

/// 某个课程的会话日志目录：与状态库**同目录**的 `chat-<课程键>/`（便于整包搬走）。
///
/// 会话日志是交流线的事实源（`session.jsonl` 就在这个目录里），所以路径规则放 config，
/// 由 core 的两条线（对话 / 支线）共用，免得它们互相依赖。
///
/// 课程键现在是**学习需求提示词**（可能很长、带 `/` 等字符），所以文件名一律走
/// [`slugify_domain`]；老库已有的原始目录名（`chat-<原领域名>/`）仍在场时回退使用。
pub fn chat_session_dir(db_path: &Path, domain: &str) -> PathBuf {
    // 裸文件名（`state.db`）的 parent 是空路径而不是 None，显式兜底到当前目录
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let slugged = base.join(format!("chat-{}", slugify_domain(domain)));
    if slugged.exists() {
        return slugged;
    }
    legacy_path(base, "chat-", "", domain).unwrap_or(slugged)
}

/// 某个课程的费曼检查事实源：与状态库**同目录**的 `check-<课程键>.jsonl`。
///
/// 线③ 的事实源是一条 append-only 的 JSONL（一次检查一行），和会话目录一样
/// 放在库旁边——整包搬走时不会漏。课程键同样走 slug；老文件存在时回退。
pub fn check_log_path(db_path: &Path, domain: &str) -> PathBuf {
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let slugged = base.join(format!("check-{}.jsonl", slugify_domain(domain)));
    if slugged.exists() {
        return slugged;
    }
    legacy_path(base, "check-", ".jsonl", domain).unwrap_or(slugged)
}

/// 老版本用原始课程键拼文件名（含空格 / 中文，但不该有路径分隔符）。
///
/// 只在「原始键安全 + 该路径确实存在」时回退——既不丢老会话，也不接受 `../` 越界。
fn legacy_path(base: &Path, prefix: &str, suffix: &str, domain: &str) -> Option<PathBuf> {
    if domain.is_empty()
        || domain.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || domain.contains("..")
        || domain.chars().any(char::is_control)
    {
        return None;
    }
    let path = base.join(format!("{prefix}{domain}{suffix}"));
    path.exists().then_some(path)
}

/// 一门课在磁盘上的**应用私有**文件（删除课程用）。
///
/// 只收课程自己的东西：会话目录 / 检查日志 / 研究资料工作区 / 阶段会话目录 /
/// 老单文件会话。用户选的 `course_dir` 本身不在这里，只收它下面的
/// `.ariadne/research-<slug>`；`.ariadne/shell` 按工具调用分目录，不属于某门课。
///
/// 当前 slug 与老原始名两个候选都收（老库可能还在用后者）；去重后返回。
pub fn course_artifacts(db_path: &Path, domain: &str, course_dir: Option<&Path>) -> Vec<PathBuf> {
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let slug = slugify_domain(domain);
    let mut out = Vec::new();
    let mut push = |path: PathBuf| {
        if !out.contains(&path) {
            out.push(path);
        }
    };

    push(base.join(format!("chat-{slug}")));
    if let Some(legacy) = legacy_path(base, "chat-", "", domain) {
        push(legacy);
    }
    push(base.join(format!("check-{slug}.jsonl")));
    if let Some(legacy) = legacy_path(base, "check-", ".jsonl", domain) {
        push(legacy);
    }

    // 资料工作区：无 course_dir 在 app 数据目录，有 course_dir 在 <course_dir>/.ariadne。
    // 两个候选都收：课程目录后来才设置 / 取消时，旧位置可能还有一份。
    push(base.join(format!("research-{slug}")));
    if let Some(dir) = course_dir {
        push(dir.join(".ariadne").join(format!("research-{slug}")));
    }

    push(course_sessions_dir(base, domain));
    push(base.join(format!("session-{slug}.jsonl")));
    if let Some(legacy) = legacy_path(base, "session-", ".jsonl", domain) {
        push(legacy);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_db_path_joins_base() {
        let p = state_db_path_at(Path::new("C:/tmp/ariadne"));
        assert!(p.ends_with("state.db"));
        assert_eq!(p, PathBuf::from("C:/tmp/ariadne").join("state.db"));
    }

    #[test]
    fn check_log_sits_beside_the_state_db() {
        assert_eq!(
            check_log_path(Path::new("runs/state-Python.db"), "Python"),
            PathBuf::from("runs").join("check-Python.jsonl")
        );
        assert_eq!(
            check_log_path(Path::new("state.db"), "Rust"),
            PathBuf::from(".").join("check-Rust.jsonl")
        );
    }

    #[test]
    fn app_data_dir_is_under_ariadne() {
        assert!(app_data_dir().ends_with("ariadne"));
    }

    #[test]
    fn chat_session_dir_sits_beside_the_state_db() {
        let dir = chat_session_dir(Path::new("runs/state-Python.db"), "Python");
        assert_eq!(dir, PathBuf::from("runs").join("chat-Python"));
    }

    #[test]
    fn chat_session_dir_without_parent_falls_back_to_cwd() {
        let dir = chat_session_dir(Path::new("state.db"), "Rust");
        assert_eq!(dir, PathBuf::from(".").join("chat-Rust"));
    }

    /// 需求提示词可能很长、带空格 / 斜杠；文件名要走 slug，且不能逃出库目录。
    #[test]
    fn prompt_keys_are_slugged_and_cannot_escape() {
        let dir = chat_session_dir(Path::new("runs/state.db"), "我想学 Python/异步");
        assert_eq!(dir, PathBuf::from("runs").join("chat-我想学-Python异步"));
        let log = check_log_path(Path::new("runs/state.db"), "a/../../b");
        assert_eq!(log.parent(), Some(Path::new("runs")));
        assert!(!log
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .contains('/'));
    }

    /// 老版本的原始目录名仍要能读到（不因为换了 slug 规则丢老会话）。
    #[test]
    fn legacy_raw_dir_is_used_when_present() {
        let root = std::env::temp_dir().join(format!("ariadne-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("chat-Python 异步")).unwrap();
        let dir = chat_session_dir(&root.join("state.db"), "Python 异步");
        assert_eq!(dir, root.join("chat-Python 异步"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn course_artifacts_cover_slug_legacy_and_course_dir_but_not_source_dir() {
        let root = std::env::temp_dir().join(format!("ariadne-artifacts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("chat-Python 异步")).unwrap();
        std::fs::create_dir_all(root.join("sessions/Python-异步")).unwrap();
        std::fs::write(root.join("check-Python 异步.jsonl"), "x").unwrap();
        std::fs::write(root.join("session-Python 异步.jsonl"), "x").unwrap();
        let course = root.join("course");
        std::fs::create_dir_all(course.join(".ariadne/research-Python-异步")).unwrap();
        std::fs::create_dir_all(course.join(".ariadne/shell")).unwrap();

        let paths = course_artifacts(&root.join("state.db"), "Python 异步", Some(&course));
        let has = |p: PathBuf| paths.contains(&p);
        assert!(has(root.join("chat-Python-异步")), "当前 slug 目录");
        assert!(has(root.join("chat-Python 异步")), "老原始名目录");
        assert!(has(root.join("check-Python-异步.jsonl")));
        assert!(has(root.join("check-Python 异步.jsonl")));
        assert!(has(root.join("research-Python-异步")));
        assert!(has(course.join(".ariadne/research-Python-异步")));
        assert!(has(root.join("sessions/Python-异步")));
        assert!(has(root.join("session-Python-异步.jsonl")));
        assert!(has(root.join("session-Python 异步.jsonl")));
        assert!(!has(course.clone()), "用户课程目录本身不能删");
        assert!(
            !has(course.join(".ariadne/shell")),
            "shell 日志按工具调用分目录，不属于某门课"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
