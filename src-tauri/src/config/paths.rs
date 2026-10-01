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
}
