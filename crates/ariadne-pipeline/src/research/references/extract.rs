//! 从用户选择的文件里抽正文（PDF / Office / EPUB / HTML / 纯文本）。
//!
//! 判型先看内容再信扩展名：PDF 必须 `%PDF`，docx / pptx / epub 必须是 zip。
//! 扫描件（图片型 PDF）抽不出文字时明确报错，不拿空壳当资料。

use std::io::{Cursor, Read, Seek};
use std::path::Path;

use ariadne_agent::tools::web::html;

use super::text;
use super::types::{MAX_REFERENCE_BYTES, MAX_REFERENCE_CHARS};

/// 单个压缩包条目的解压上限（防 zip 炸弹）。
const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;

/// 抽取结果。
pub(super) struct Extracted {
    /// 用户看到的标题（原文件名）。
    pub(super) title: String,
    /// 格式（pdf / docx / pptx / epub / html / text）。
    pub(super) kind: &'static str,
    /// 抽出的正文（已规范化、截断）。
    pub(super) text: String,
    /// 是否因超长被截断。
    pub(super) truncated: bool,
}

/// 抽取一份参考资料；错误信息面向用户（会带文件名）。
pub(super) fn extract(path: &Path) -> Result<Extracted, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("读不到文件：{e}"))?;
    if !meta.is_file() {
        return Err("不是文件".to_string());
    }
    if meta.len() > MAX_REFERENCE_BYTES {
        return Err(format!(
            "文件 {} 字节，超过上限 {} 字节",
            meta.len(),
            MAX_REFERENCE_BYTES
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("读取失败：{e}"))?;
    let title = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("参考资料")
        .to_string();
    let kind = detect(path, &bytes)?;
    let raw = match kind {
        "pdf" => pdf_text(&bytes)?,
        "docx" | "pptx" | "epub" => zip_text(&bytes, kind)?,
        "html" => html::to_text(&decode_text(&bytes)),
        _ => decode_text(&bytes),
    };
    let text = text::normalize(&raw);
    if text.is_empty() {
        return Err("没有抽取出可读文字（扫描件 / 图片型 PDF 暂不支持）".to_string());
    }
    let (text, truncated) = text::truncate(text, MAX_REFERENCE_CHARS);
    Ok(Extracted {
        title,
        kind,
        text,
        truncated,
    })
}

/// 是否图片（按扩展名；图片内容不可读时走 OCR / 说明路径）。
pub(super) fn is_image(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff"
    )
}

/// 是否视频（按扩展名；本地视频当前只登记元信息，不做转写）。
pub(super) fn is_video(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v"
    )
}

/// 是否直接指向媒体文件的 URL。
pub(super) fn media_url_kind(url: &str) -> Option<&'static str> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let path = Path::new(path);
    if is_image(path) {
        Some("image")
    } else if is_video(path) {
        Some("video")
    } else {
        None
    }
}

/// 小写扩展名。
fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// 判型：内容特征优先，扩展名只用于区分同类容器与纯文本。
fn detect(path: &Path, bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.starts_with(b"%PDF") {
        return Ok("pdf");
    }
    let ext = extension(path);
    if bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
    {
        return match ext.as_str() {
            "docx" => Ok("docx"),
            "pptx" => Ok("pptx"),
            "epub" => Ok("epub"),
            _ => Err("无法识别这个压缩包（支持 .docx / .pptx / .epub）".to_string()),
        };
    }
    match ext.as_str() {
        "html" | "htm" | "xhtml" => Ok("html"),
        "md" | "markdown" => Ok("markdown"),
        "txt" | "text" | "csv" | "json" | "xml" | "yaml" | "yml" | "toml" | "log" | "rs"
        | "py" | "js" | "ts" | "java" | "c" | "h" | "cpp" | "go" | "sql" | "sh" => Ok("text"),
        "pdf" => Err("扩展名是 .pdf，但内容不是 PDF".to_string()),
        "docx" | "pptx" | "epub" => Err("扩展名与内容不符（不是有效的压缩包）".to_string()),
        _ => Err(
            "暂不支持这种文件类型（支持 PDF / DOCX / PPTX / EPUB / HTML / Markdown / 纯文本 / 图片 / 视频）"
                .to_string(),
        ),
    }
}

/// PDF 抽文。pdf-extract 对损坏文件会 panic，这里兜住——一份坏资料不该拖垮整轮生成。
fn pdf_text(bytes: &[u8]) -> Result<String, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pdf_extract::extract_text_from_mem(bytes)
    })) {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(error)) => Err(format!("PDF 解析失败：{error}")),
        Err(_) => Err("PDF 解析失败（文件可能损坏或加密）".to_string()),
    }
}

/// docx / pptx / epub：zip 容器内抽文本。
fn zip_text(bytes: &[u8], kind: &str) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("压缩包解析失败：{error}"))?;
    match kind {
        "docx" => {
            let xml = read_zip_entry(&mut archive, "word/document.xml")?
                .ok_or_else(|| "DOCX 里没有 word/document.xml".to_string())?;
            Ok(xml_text(&decode_text(&xml), "w:t", "w:p"))
        }
        "pptx" => {
            let mut slides: Vec<(u32, usize)> = Vec::new();
            for index in 0..archive.len() {
                let file = archive
                    .by_index(index)
                    .map_err(|error| format!("读取压缩包目录失败：{error}"))?;
                let name = file
                    .name()
                    .map_err(|error| format!("读取压缩包条目名失败：{error}"))?
                    .into_owned();
                if let Some(number) = slide_number(&name) {
                    slides.push((number, index));
                }
            }
            slides.sort_by_key(|(number, _)| *number);
            let mut out = String::new();
            for (number, index) in slides {
                let xml = read_zip_index(&mut archive, index)?;
                out.push_str(&format!("## 第 {number} 页\n"));
                out.push_str(&xml_text(&decode_text(&xml), "a:t", "a:p"));
                out.push('\n');
            }
            if out.trim().is_empty() {
                return Err("PPTX 里没有可读的幻灯片文字".to_string());
            }
            Ok(out)
        }
        "epub" => {
            let mut files: Vec<String> = Vec::new();
            for index in 0..archive.len() {
                let file = archive
                    .by_index(index)
                    .map_err(|error| format!("读取压缩包目录失败：{error}"))?;
                let name = file
                    .name()
                    .map_err(|error| format!("读取压缩包条目名失败：{error}"))?
                    .into_owned();
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
                {
                    files.push(name);
                }
            }
            files.sort();
            let mut out = String::new();
            for name in files {
                let raw = read_zip_entry(&mut archive, &name)?.unwrap_or_default();
                out.push_str(&html::to_text(&decode_text(&raw)));
                out.push_str("\n\n");
            }
            if out.trim().is_empty() {
                return Err("EPUB 里没有可读的正文".to_string());
            }
            Ok(out)
        }
        _ => Err("内部错误：未知压缩包类型".to_string()),
    }
}

/// `ppt/slides/slideN.xml` → N。
fn slide_number(name: &str) -> Option<u32> {
    if !name.starts_with("ppt/slides/") {
        return None;
    }
    let base = name.rsplit('/').next()?;
    base.strip_prefix("slide")?
        .strip_suffix(".xml")?
        .parse()
        .ok()
}

/// 按条目名读一个 zip 条目（不存在返回 `None`）。
fn read_zip_entry<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<Option<Vec<u8>>, String> {
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|error| format!("读取压缩包条目失败：{error}"))?;
        let entry = file
            .name()
            .map_err(|error| format!("读取压缩包条目名失败：{error}"))?
            .into_owned();
        if entry == name {
            return read_zip_file(&mut file).map(Some);
        }
    }
    Ok(None)
}

/// 按索引读一个 zip 条目。
fn read_zip_index<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    index: usize,
) -> Result<Vec<u8>, String> {
    let mut file = archive
        .by_index(index)
        .map_err(|error| format!("读取压缩包条目失败：{error}"))?;
    read_zip_file(&mut file)
}

/// 读条目内容（带上限；解压后超限直接报错）。
fn read_zip_file<R: Read + ?Sized>(
    file: &mut zip::read::ZipFile<'_, R>,
) -> Result<Vec<u8>, String> {
    if file.size() > MAX_ENTRY_BYTES {
        return Err(format!(
            "压缩包条目 {} 解压后超过上限 {MAX_ENTRY_BYTES} 字节",
            file.name()
                .map(|name| name.into_owned())
                .unwrap_or_default()
        ));
    }
    let mut buffer = Vec::new();
    file.take(MAX_ENTRY_BYTES + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| format!("解压条目失败：{error}"))?;
    if buffer.len() as u64 > MAX_ENTRY_BYTES {
        return Err("压缩包条目的解压大小超过上限".to_string());
    }
    Ok(buffer)
}

/// 从 Office XML 里按文档顺序抽文本：`text_tag` 是文本节点，`para_tag` 是段落。
fn xml_text(xml: &str, text_tag: &str, para_tag: &str) -> String {
    let open = format!("<{text_tag}");
    let close = format!("</{text_tag}>");
    let close_para = format!("</{para_tag}>");
    let mut out = String::new();
    let mut cursor = 0;
    while cursor < xml.len() {
        let Some(at) = xml[cursor..].find('<').map(|offset| cursor + offset) else {
            break;
        };
        if xml[at..].starts_with(&open) {
            let boundary = xml[at + open.len()..]
                .chars()
                .next()
                .is_some_and(|ch| ch == '>' || ch == '/' || ch.is_whitespace());
            if boundary {
                if let Some(gt) = xml[at..].find('>') {
                    let content_start = at + gt + 1;
                    if let Some(end) = xml[content_start..].find(&close) {
                        out.push_str(&html::decode_entities(
                            &xml[content_start..content_start + end],
                        ));
                        cursor = content_start + end + close.len();
                        continue;
                    }
                }
            }
        } else if xml[at..].starts_with(&close_para) {
            out.push('\n');
            cursor = at + close_para.len();
            continue;
        }
        cursor = at + 1;
    }
    out
}

/// 字节 → 字符串：BOM 优先，UTF-8 失败后按 GB18030 兜底（中文教材常见）。
fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode(rest).0.into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return encoding_rs::UTF_16BE.decode(rest).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::GB18030.decode(bytes).0.into_owned(),
    }
}
