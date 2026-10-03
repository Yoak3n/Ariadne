//! 数据目录与学习状态库路径。

use std::path::{Path, PathBuf};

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

/// 某个领域的会话日志目录：与状态库**同目录**的 `chat-<领域>/`（便于整包搬走）。
///
/// 会话日志是交流线的事实源（`session.jsonl` 就在这个目录里），所以路径规则放 config，
/// 由 core 的两条线（对话 / 支线）共用，免得它们互相依赖。
pub fn chat_session_dir(db_path: &Path, domain: &str) -> PathBuf {
    // 裸文件名（`state.db`）的 parent 是空路径而不是 None，显式兜底到当前目录
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    base.join(format!("chat-{domain}"))
}

/// 某个领域的费曼检查事实源：与状态库**同目录**的 `check-<领域>.jsonl`。
///
/// 线③ 的事实源是一条 append-only 的 JSONL（一次检查一行），和会话目录一样
/// 放在库旁边——整包搬走时不会漏。
pub fn check_log_path(db_path: &Path, domain: &str) -> PathBuf {
    let base = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    base.join(format!("check-{domain}.jsonl"))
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
}
