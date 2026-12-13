//! 配置文件路径候选：桌面端的查找顺序（CLI 的缺省仍是当前目录 `./`）。
//!
//! 仓库根与上一级都找，是为了从 `crates/ariadne-gpui` 或仓库根启动时都能命中
//! 开发者的 `ariadne.local.toml`；最后回落应用数据目录（正式安装后的唯一位置）。

use std::path::PathBuf;

use crate::run::paths::app_data_dir;
use crate::run::DEFAULT_CONFIG_FILE;

/// 配置文件候选：`./` → `../` → 应用数据目录。
pub fn config_candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from(DEFAULT_CONFIG_FILE),
        PathBuf::from("..").join(DEFAULT_CONFIG_FILE),
        app_data_dir().join(DEFAULT_CONFIG_FILE),
    ]
}

/// 当前生效的配置文件：第一个存在的候选；都不存在时用应用数据目录。
///
/// 读与写共用这一条，保证设置页保存后，生成 / 对话立刻读到同一份文件。
pub fn active_config_path() -> PathBuf {
    config_candidates()
        .into_iter()
        .find(|path| path.exists())
        .unwrap_or_else(|| app_data_dir().join(DEFAULT_CONFIG_FILE))
}
