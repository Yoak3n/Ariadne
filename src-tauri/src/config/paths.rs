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
