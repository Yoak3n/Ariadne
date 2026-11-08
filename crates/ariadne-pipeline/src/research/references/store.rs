//! 参考资料的落地与清单：按类型准备 → 写工作区 → 维护 manifest 与索引。
//!
//! 处理原则：**能读的抽成正文，不能读的写清楚为什么**。index.md 是 agent 的入口；
//! 新跑（`resume = false`）清掉旧资料，续跑保留并按内容指纹去重后合并。

use std::path::Path;

use ariadne_agent::domain::snippet;
use ariadne_agent::tools::web::WebClient;

use super::index;
use super::media;
use super::naming::sanitize_stem;
use super::prepare::{prepare, Prepared};
use super::text;
use super::types::{ReferenceEntry, ReferenceInput, INDEX_FILE, MANIFEST_FILE, MAX_REFERENCES};

/// 参考资料目录（工作区相对路径）。
const REFERENCE_DIR: &str = "references";

/// 抽取并落地本次选择的参考资料；返回**本次 run 可用的全部资料**（含续跑恢复的）。
pub(crate) async fn ingest(
    workspace: &Path,
    inputs: &[ReferenceInput],
    resume: bool,
) -> Result<Vec<ReferenceEntry>, String> {
    let dir = workspace.join(REFERENCE_DIR);
    if !resume {
        // 新跑 = 新课程：上一轮的资料不继承（避免用户没选却悄悄沿用旧材料）
        if dir.exists() {
            std::fs::remove_dir_all(&dir)
                .map_err(|error| format!("清理旧参考资料失败（{}）：{error}", dir.display()))?;
        }
    }
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("创建参考资料目录失败（{}）：{error}", dir.display()))?;
    std::fs::create_dir_all(media::media_dir(workspace))
        .map_err(|error| format!("创建媒体目录失败：{error}"))?;

    let manifest_path = dir.join(MANIFEST_FILE);
    let mut entries = load_manifest(&manifest_path)?;
    let web = WebClient::new();

    // 主教材：最多一份。本次显式标记时先清掉旧标记（续跑换主教材不叠加）。
    let primary_inputs = inputs.iter().filter(|input| input.primary).count();
    if primary_inputs > 1 {
        return Err("参考资料里只能标记一份主教材".to_string());
    }
    if primary_inputs == 1 {
        for entry in &mut entries {
            entry.primary = false;
        }
    }

    for input in inputs {
        let input = input.normalized()?;
        let index = entries.len() + 1;
        let prepared = prepare(&web, &input, workspace, index).await?;
        if let Some(existing) = entries
            .iter_mut()
            .find(|entry| entry.content_hash == prepared.hash)
        {
            if input.primary {
                existing.primary = true;
            }
            continue;
        }
        if entries.len() >= MAX_REFERENCES {
            return Err(format!(
                "参考资料最多 {MAX_REFERENCES} 份；「{}」没有加入",
                prepared.title
            ));
        }
        entries.push(write_entry(&dir, index, prepared, input.primary)?);
    }

    save_manifest(&manifest_path, &entries)?;
    let index_text = index::render(workspace, &entries);
    std::fs::write(dir.join(INDEX_FILE), index_text)
        .map_err(|error| format!("写参考资料索引失败：{error}"))?;
    Ok(entries)
}

/// 把一份资料写成工作区文件并生成索引项。
fn write_entry(
    dir: &Path,
    index: usize,
    prepared: Prepared,
    primary: bool,
) -> Result<ReferenceEntry, String> {
    let stem = sanitize_stem(&prepared.title);
    let file_name = format!("{index:02}-{stem}.md");
    if let Some((media_name, bytes)) = &prepared.media {
        let media_path = dir.join("media").join(media_name);
        std::fs::write(&media_path, bytes)
            .map_err(|error| format!("写媒体文件失败（{}）：{error}", media_path.display()))?;
    }
    let content = prepared
        .text
        .as_deref()
        .or(prepared.note.as_deref())
        .unwrap_or("");
    let body = format!(
        "# {}\n\n来源：{}\n\n{}",
        prepared.title, prepared.source, content
    );
    std::fs::write(dir.join(&file_name), body).map_err(|error| {
        format!(
            "写参考资料失败（{}）：{error}",
            dir.join(&file_name).display()
        )
    })?;
    Ok(ReferenceEntry {
        title: prepared.title,
        source: prepared.source,
        file: format!("{REFERENCE_DIR}/{file_name}"),
        content_hash: prepared.hash,
        chars: prepared
            .text
            .as_deref()
            .map(|text| text.chars().count())
            .unwrap_or(0),
        kind: prepared.kind,
        truncated: prepared.truncated,
        snippet: snippet(content),
        preview: text::preview(content, 600),
        readable: prepared.readable,
        note: prepared.note,
        primary,
    })
}

/// 读清单；不存在 = 空（续跑但没有资料是合法状态）。
fn load_manifest(path: &Path) -> Result<Vec<ReferenceEntry>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|error| format!("参考资料清单损坏（{}）：{error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("读参考资料清单失败（{}）：{error}", path.display())),
    }
}

/// 写清单（只改自己管的 `references/`）。
fn save_manifest(path: &Path, entries: &[ReferenceEntry]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(entries)
        .map_err(|error| format!("序列化参考资料清单失败：{error}"))?;
    std::fs::write(path, text)
        .map_err(|error| format!("写参考资料清单失败（{}）：{error}", path.display()))
}
