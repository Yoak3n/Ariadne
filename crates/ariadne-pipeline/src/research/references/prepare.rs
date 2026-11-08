//! 按类型准备一份资料：本地文件 / URL / 粘贴文本。
//!
//! 「准备」只产出待落地内容（正文或说明 + 可选媒体字节），不写清单；
//! 清单与文件命名由 [`super::store`] 统一处理。

use std::path::Path;

use ariadne_agent::domain::{content_hash, content_hash_bytes};
use ariadne_agent::tools::web::WebClient;

use super::extract::{extract, is_image, is_video, media_url_kind};
use super::media;
use super::naming::{extension, file_name, sanitize_stem, url_extension, url_name};
use super::text;
use super::types::{ReferenceInput, MAX_REFERENCE_BYTES, MAX_REFERENCE_CHARS};
use super::web;

/// 一份待落地的资料（文本或说明 + 可选媒体字节）。
pub(super) struct Prepared {
    pub(super) title: String,
    pub(super) source: String,
    pub(super) kind: String,
    pub(super) text: Option<String>,
    pub(super) note: Option<String>,
    pub(super) readable: bool,
    pub(super) hash: String,
    pub(super) truncated: bool,
    /// `(媒体文件名, 字节)`；媒体文件名已含序号前缀。
    pub(super) media: Option<(String, Vec<u8>)>,
}

/// 按类型分路准备一份资料。
pub(super) async fn prepare(
    web: &WebClient,
    input: &ReferenceInput,
    workspace: &Path,
    index: usize,
) -> Result<Prepared, String> {
    match input.kind.as_str() {
        "file" => prepare_file(input, index),
        "url" => prepare_url(web, input, workspace, index).await,
        "text" => Ok(prepare_text(input)),
        other => Err(format!("未知的资料类型「{other}」")),
    }
}

/// 本地文件：文本类抽取；图片尝试 OCR；视频只登记说明。
fn prepare_file(input: &ReferenceInput, index: usize) -> Result<Prepared, String> {
    let path = Path::new(&input.value);
    let meta = std::fs::metadata(path).map_err(|error| format!("读不到文件：{error}"))?;
    if !meta.is_file() {
        return Err("不是文件".to_string());
    }
    if meta.len() > MAX_REFERENCE_BYTES {
        return Err(format!(
            "文件 {} 字节，超过上限 {MAX_REFERENCE_BYTES} 字节",
            meta.len()
        ));
    }
    let title = input
        .title
        .clone()
        .unwrap_or_else(|| file_name(path, "参考资料"));
    let source = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned();
    if is_image(path) {
        let bytes = std::fs::read(path).map_err(|error| format!("读取图片失败：{error}"))?;
        let hash = content_hash_bytes(&bytes);
        let media_name = format!(
            "{index:02}-{}.{}",
            sanitize_stem(&title),
            extension(path).unwrap_or("img")
        );
        let note = match media::ocr_image(path) {
            Some(text) => {
                return Ok(Prepared {
                    title,
                    source,
                    kind: "image".into(),
                    text: Some(text),
                    note: Some(format!(
                        "图片经 OCR 抽取；原图：references/media/{media_name}"
                    )),
                    readable: true,
                    hash,
                    truncated: false,
                    media: Some((media_name, bytes)),
                });
            }
            None => format!(
                "{}；原图：references/media/{media_name}",
                media::image_note(path)
            ),
        };
        return Ok(Prepared {
            title,
            source,
            kind: "image".into(),
            text: None,
            note: Some(note),
            readable: false,
            hash,
            truncated: false,
            media: Some((media_name, bytes)),
        });
    }
    if is_video(path) {
        let hash = file_fingerprint(path)?;
        return Ok(Prepared {
            title,
            source,
            kind: "video".into(),
            text: None,
            note: Some(media::local_video_note(path)),
            readable: false,
            hash,
            truncated: false,
            media: None,
        });
    }
    let extracted = extract(path)?;
    let title = input.title.clone().unwrap_or(extracted.title);
    let hash = content_hash(&extracted.text);
    Ok(Prepared {
        title,
        source,
        kind: extracted.kind.to_string(),
        text: Some(extracted.text),
        note: None,
        readable: true,
        hash,
        truncated: extracted.truncated,
        media: None,
    })
}

/// URL：网页抓正文；图片下载后 OCR；视频尝试字幕 / 页面简介。
async fn prepare_url(
    web: &WebClient,
    input: &ReferenceInput,
    workspace: &Path,
    index: usize,
) -> Result<Prepared, String> {
    let url = input.value.clone();
    if let Some(kind) = media_url_kind(&url) {
        if kind == "image" {
            let bytes = web::download(web, &url, MAX_REFERENCE_BYTES as usize).await?;
            let hash = content_hash_bytes(&bytes);
            let title = input.title.clone().unwrap_or_else(|| url_name(&url));
            let media_name = format!(
                "{index:02}-{}.{}",
                sanitize_stem(&title),
                url_extension(&url).unwrap_or("img")
            );
            let note = match ocr_bytes(&bytes, &media_name) {
                Some(text) => {
                    return Ok(Prepared {
                        title,
                        source: url,
                        kind: "image".into(),
                        text: Some(text),
                        note: Some(format!(
                            "在线图片经 OCR 抽取；原图：references/media/{media_name}"
                        )),
                        readable: true,
                        hash,
                        truncated: false,
                        media: Some((media_name, bytes)),
                    });
                }
                None => format!(
                    "在线图片（{} 字节）。没有从图片里抽出文字（未安装 tesseract OCR，\
                     或图片本身没有可识别文字）；agent 不能读取图片内容。\
                     原图已存到 references/media/{media_name}，但不要据此声称看过。",
                    bytes.len()
                ),
            };
            return Ok(Prepared {
                title,
                source: url,
                kind: "image".into(),
                text: None,
                note: Some(note),
                readable: false,
                hash,
                truncated: false,
                media: Some((media_name, bytes)),
            });
        }
        // 直链视频：没有转写能力，只登记说明。
        return Ok(Prepared {
            title: input.title.clone().unwrap_or_else(|| url_name(&url)),
            source: url.clone(),
            kind: "video".into(),
            text: None,
            note: Some(media::online_video_note(&url, false)),
            readable: false,
            hash: content_hash(&url),
            truncated: false,
            media: None,
        });
    }

    // 在线视频：先试字幕（不依赖页面 HTML），拿不到再抓页面简介；页面也抓不到
    // 就登记成「不可读视频」——用户明确选了这个 URL，不该让整轮生成失败。
    if is_video_page(&url) {
        let title = input.title.clone().unwrap_or_else(|| url_name(&url));
        if let Some(subtitles) = media::video_subtitles(&url, &media::media_dir(workspace)) {
            return Ok(Prepared {
                title,
                source: url,
                kind: "video".into(),
                text: Some(format!("视频字幕：\n{subtitles}")),
                note: Some("在线视频：已用 yt-dlp 抽取字幕".to_string()),
                readable: true,
                hash: content_hash(&subtitles),
                truncated: false,
                media: None,
            });
        }
        return match web::fetch_document(web, &url).await {
            Ok(document) => {
                let hash = content_hash(&document.text);
                let note = media::online_video_note(&url, true);
                Ok(Prepared {
                    title,
                    source: document.url,
                    kind: "video".into(),
                    text: Some(document.text),
                    note: Some(note),
                    readable: true,
                    hash,
                    truncated: document.truncated,
                    media: None,
                })
            }
            Err(error) => Ok(Prepared {
                title,
                source: url.clone(),
                kind: "video".into(),
                text: None,
                note: Some(format!(
                    "{}（页面抓取也失败：{error}）",
                    media::online_video_note(&url, false)
                )),
                readable: false,
                hash: content_hash(&url),
                truncated: false,
                media: None,
            }),
        };
    }

    let document = web::fetch_document(web, &url).await?;
    let title = input.title.clone().unwrap_or(document.title);
    let hash = content_hash(&document.text);
    Ok(Prepared {
        title,
        source: document.url,
        kind: "url".into(),
        text: Some(document.text),
        note: None,
        readable: true,
        hash,
        truncated: document.truncated,
        media: None,
    })
}

/// 粘贴长文本：直接落正文。
fn prepare_text(input: &ReferenceInput) -> Prepared {
    let text = input.value.trim().to_string();
    let (text, truncated) = text::truncate(text, MAX_REFERENCE_CHARS);
    let title = input
        .title
        .clone()
        .unwrap_or_else(|| first_line_title(&text).unwrap_or_else(|| "粘贴资料".to_string()));
    Prepared {
        title,
        source: "（用户粘贴的文本）".to_string(),
        kind: "text".into(),
        hash: content_hash(&text),
        text: Some(text),
        note: None,
        readable: true,
        truncated,
        media: None,
    }
}

/// 大文件指纹：读前 1MiB + 文件大小（视频不做全量读）。
fn file_fingerprint(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|error| format!("读取失败：{error}"))?;
    let mut head = Vec::new();
    file.take(1024 * 1024)
        .read_to_end(&mut head)
        .map_err(|error| format!("读取失败：{error}"))?;
    let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    Ok(content_hash_bytes(
        format!("{size}:{}", content_hash_bytes(&head)).as_bytes(),
    ))
}

/// 在线视频站点（只对这些尝试 yt-dlp，避免对普通网页白跑一遍）。
fn is_video_page(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    [
        "youtube.com",
        "youtu.be",
        "bilibili.com",
        "vimeo.com",
        "ted.com",
    ]
    .iter()
    .any(|host| lower.contains(host))
}

/// 对内存里的图片字节做 OCR（先落到临时文件再交给 tesseract）。
fn ocr_bytes(bytes: &[u8], media_name: &str) -> Option<String> {
    let dir = std::env::temp_dir().join(format!("ariadne-ocr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(media_name);
    std::fs::write(&path, bytes).ok()?;
    let text = media::ocr_image(&path);
    let _ = std::fs::remove_dir_all(&dir);
    text
}

/// 首行当标题（去掉 Markdown 标题符号，限 60 字）。
fn first_line_title(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?
        .trim_start_matches('#')
        .trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(60).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_line_title_drops_markdown_heading() {
        assert_eq!(
            first_line_title("\n## 线性代数笔记\n正文").as_deref(),
            Some("线性代数笔记")
        );
    }
}
