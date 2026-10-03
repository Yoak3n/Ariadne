//! 应用设置（可持久化的小状态）。
//!
//! 目前只存一样：**上次打开的学习状态库路径**——桌面端顶栏「库路径」的粘性，
//! 免得每次启动重敲（开发期常指 `runs/state-<领域>.db`）。
//!
//! 落 `{app_data_dir}/settings.json`，目录规则与日志/状态库同源（见 [`super::paths`]）。
//! 读写全收 `&Path`，测试喂临时目录即可（口径同 `paths::state_db_path_at`）。
//! 坏文件不报错：设置丢了不该让应用起不来，读失败一律回缺省。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::paths;

/// 应用设置。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// 上次打开的学习状态库路径（缺省 = 没设过，走应用数据目录的默认库）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db_path: Option<String>,
}

/// 归一化：去掉首尾空白，全空白视同没设过。
pub fn normalize(path: Option<String>) -> Option<String> {
    path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty())
}

/// 设置文件路径：`<base>/settings.json`。
pub fn settings_path_at(base: &Path) -> PathBuf {
    base.join("settings.json")
}

/// 默认设置文件（应用数据目录下）。
pub fn settings_path() -> PathBuf {
    settings_path_at(&paths::app_data_dir())
}

/// 读设置；文件缺失或坏掉一律回缺省。
pub fn load_at(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// 读默认设置。
pub fn load() -> Settings {
    load_at(&settings_path())
}

/// 写设置（父目录不存在则建）。
pub fn save_at(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建设置目录 {} 失败: {e}", parent.display()))?;
    }
    let text =
        serde_json::to_string_pretty(settings).map_err(|e| format!("序列化设置失败: {e}"))?;
    std::fs::write(path, text).map_err(|e| format!("写设置 {} 失败: {e}", path.display()))
}

/// 更新「上次打开的库路径」并落盘（`None` / 空白 = 清掉该字段）。
///
/// 读改写而不是整份覆盖：别的字段（以后加的）不因这一次保存而丢。
pub fn remember_db_path_at(path: &Path, db_path: Option<String>) -> Result<(), String> {
    let mut settings = load_at(path);
    settings.db_path = normalize(db_path);
    save_at(path, &settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ariadne-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn remembers_and_reads_back_a_trimmed_path() {
        let dir = temp_dir("roundtrip");
        let path = settings_path_at(&dir);

        assert_eq!(load_at(&path), Settings::default());
        remember_db_path_at(&path, Some("  runs/state-Python.db ".into())).unwrap();
        assert_eq!(
            load_at(&path).db_path.as_deref(),
            Some("runs/state-Python.db")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn blank_path_clears_the_field_but_keeps_the_file() {
        let dir = temp_dir("clear");
        let path = settings_path_at(&dir);

        remember_db_path_at(&path, Some("a.db".into())).unwrap();
        remember_db_path_at(&path, Some("   ".into())).unwrap();

        assert_eq!(load_at(&path).db_path, None);
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_reads_as_default_instead_of_failing() {
        let dir = temp_dir("broken");
        let path = settings_path_at(&dir);
        std::fs::write(&path, "{ 这不是 json").unwrap();

        assert_eq!(load_at(&path), Settings::default());
        // 坏文件仍可被下一次保存修好
        remember_db_path_at(&path, Some("b.db".into())).unwrap();
        assert_eq!(load_at(&path).db_path.as_deref(), Some("b.db"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_creates_the_directory() {
        let dir = temp_dir("mkdir");
        let path = settings_path_at(&dir.join("nested"));

        save_at(
            &path,
            &Settings {
                db_path: Some("c.db".into()),
            },
        )
        .unwrap();

        assert_eq!(load_at(&path).db_path.as_deref(), Some("c.db"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
