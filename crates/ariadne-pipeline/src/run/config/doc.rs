//! `toml_edit` 读写小工具：保留用户注释与其他表，写后收紧文件权限。
//!
//! 配置文件是用户手写过的文件（CLI 与桌面端共用），写回不能重建整份文档：
//! 只改设置页负责的字段，其余原样保留。

use std::path::Path;

use toml_edit::{Array, Document, Item, Table};

/// 读一份必须存在的配置；不存在按空文档处理，解析失败带上路径。
pub fn read(path: &Path) -> Result<Document, String> {
    if !path.exists() {
        return Ok(Document::new());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读取配置文件 {} 失败: {e}", path.display()))?;
    text.parse::<Document>()
        .map_err(|e| format!("解析配置文件 {} 失败: {e}", path.display()))
}

/// 写回配置：父目录先建出来，Unix 上权限收成 0600（文件里有 key）。
pub fn write(path: &Path, doc: &Document) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建配置目录 {} 失败: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, doc.to_string())
        .map_err(|e| format!("写入配置文件 {} 失败: {e}", path.display()))?;
    restrict_permissions(path);
    Ok(())
}

/// 去空白；空串按「没给」处理。
pub fn text(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// 顶层字符串字段：`Some` 写入，`None` 删除（清空 = 回落缺省值）。
pub fn set_top(doc: &mut Document, key: &str, value: Option<&str>) {
    match value.and_then(text) {
        Some(value) => doc[key] = toml_edit::value(value),
        None => {
            doc.as_table_mut().remove(key);
        }
    }
}

/// 取（或新建）一张顶层表；已有同名非表项时报错，不覆盖用户写坏的结构。
pub fn table<'a>(doc: &'a mut Document, name: &str) -> Result<&'a mut Table, String> {
    if !doc.as_table().contains_key(name) {
        doc.as_table_mut().insert(name, Item::Table(Table::new()));
    }
    doc.as_table_mut()
        .get_mut(name)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| format!("配置项 [{name}] 不是表，请先修好配置文件"))
}

/// 字符串数组的 TOML 表示。
pub fn array(values: &[String]) -> Array {
    let mut array = Array::new();
    for value in values {
        array.push(value.as_str());
    }
    array
}

/// 写坏了且没给新 key 时备份原文件（`ariadne.local.toml.bak`）。
pub fn backup(path: &Path) {
    let backup = path.with_extension("toml.bak");
    let _ = std::fs::rename(path, backup);
}

fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}
