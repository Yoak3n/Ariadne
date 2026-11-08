//! 参考资料摄取与清单的回归测试（临时目录；不碰真实工作区、不联网）。

use std::io::Write;
use std::path::{Path, PathBuf};

use super::extract::extract;
use super::store::ingest;
use super::types::{ReferenceInput, MANIFEST_FILE};

/// 每个测试一个独立临时目录。
fn temp_workspace(tag: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("ariadne-references-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn file_input(root: &Path, name: &str, bytes: &[u8]) -> (ReferenceInput, String) {
    let path = root.join(name);
    std::fs::write(&path, bytes).unwrap();
    (
        ReferenceInput {
            kind: "file".into(),
            value: path.to_string_lossy().into_owned(),
            title: None,
            primary: false,
        },
        path.to_string_lossy().into_owned(),
    )
}

fn zip_of(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
    }
    buffer.into_inner()
}

fn read_entry(root: &Path, entry: &super::types::ReferenceEntry) -> String {
    std::fs::read_to_string(root.join(&entry.file)).unwrap()
}

/// 纯文本：落正文、写清单、生成索引。
#[tokio::test]
async fn ingest_text_writes_body_manifest_and_index() {
    let root = temp_workspace("text");
    let (input, _) = file_input(&root, "笔记.md", "# 标题\n\n正文第一段。\n".as_bytes());
    let entries = ingest(&root, &[input], false).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "笔记.md");
    assert_eq!(entries[0].kind, "markdown");
    assert!(entries[0].readable);
    assert_eq!(entries[0].content_hash.len(), 16);
    assert!(!entries[0].snippet.is_empty());
    assert!(read_entry(&root, &entries[0]).contains("正文第一段"));
    assert!(root.join("references").join(MANIFEST_FILE).exists());
    assert!(root.join("references/index.md").exists());
    let _ = std::fs::remove_dir_all(root);
}

/// 粘贴长文本：用首行当标题。
#[tokio::test]
async fn ingest_pasted_text_uses_first_line_as_title() {
    let root = temp_workspace("pasted");
    let input = ReferenceInput {
        kind: "text".into(),
        value: "\n## 线性代数笔记\n\n矩阵与向量。".into(),
        title: None,
        primary: false,
    };
    let entries = ingest(&root, &[input], false).await.unwrap();
    assert_eq!(entries[0].title, "线性代数笔记");
    assert_eq!(entries[0].kind, "text");
    assert!(entries[0].readable);
    let _ = std::fs::remove_dir_all(root);
}

/// 多种类型可以同时存在：本地文件 + 粘贴文本各留一条。
#[tokio::test]
async fn mixed_types_coexist() {
    let root = temp_workspace("mixed");
    let (file, _) = file_input(&root, "讲义.md", "# 讲义\n\n正文".as_bytes());
    let text = ReferenceInput {
        kind: "text".into(),
        value: "# 笔记\n\n另一段".into(),
        title: None,
        primary: false,
    };
    let entries = ingest(&root, &[file, text], false).await.unwrap();
    assert_eq!(entries.len(), 2);
    let kinds: Vec<&str> = entries.iter().map(|entry| entry.kind.as_str()).collect();
    assert!(kinds.contains(&"markdown"), "{kinds:?}");
    assert!(kinds.contains(&"text"), "{kinds:?}");
    let _ = std::fs::remove_dir_all(root);
}

/// 续跑：保留旧资料，合并新资料，并按内容指纹去重。
#[tokio::test]
async fn resume_merges_and_dedupes() {
    let root = temp_workspace("resume");
    let (first, _) = file_input(&root, "a.txt", b"first");
    let (second, _) = file_input(&root, "b.txt", b"second");
    assert_eq!(
        ingest(&root, std::slice::from_ref(&first), false)
            .await
            .unwrap()
            .len(),
        1
    );
    let merged = ingest(&root, &[first, second], true).await.unwrap();
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].title, "a.txt");
    assert_eq!(merged[1].title, "b.txt");
    let _ = std::fs::remove_dir_all(root);
}

/// 新跑（resume=false）不继承上一轮的资料。
#[tokio::test]
async fn new_run_drops_previous_references() {
    let root = temp_workspace("fresh");
    let (first, _) = file_input(&root, "a.txt", b"first");
    let (second, _) = file_input(&root, "b.txt", b"second");
    ingest(&root, &[first], false).await.unwrap();
    let entries = ingest(&root, &[second], false).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "b.txt");
    let _ = std::fs::remove_dir_all(root);
}

/// HTML 走正文抽取（不把标签带进正文）。
#[tokio::test]
async fn ingest_html_strips_tags() {
    let root = temp_workspace("html");
    let (input, _) = file_input(
        &root,
        "page.html",
        b"<html><body><h1>\xe6\xa0\x87\xe9\xa2\x98</h1><p>\xe6\xad\xa3\xe6\x96\x87</p></body></html>",
    );
    let entries = ingest(&root, &[input], false).await.unwrap();
    let body = read_entry(&root, &entries[0]);
    assert!(body.contains("标题"));
    assert!(body.contains("正文"));
    assert!(!body.contains("<h1>"));
    let _ = std::fs::remove_dir_all(root);
}

/// DOCX：从 `word/document.xml` 的 `<w:t>` 抽文本，段落保留换行。
#[tokio::test]
async fn ingest_docx_reads_word_text() {
    let root = temp_workspace("docx");
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>第一段</w:t></w:r></w:p>
    <w:p><w:r><w:t xml:space="preserve">第二段 &amp; 说明</w:t></w:r></w:p>
  </w:body>
</w:document>"#;
    let (input, _) = file_input(&root, "讲义.docx", &zip_of(&[("word/document.xml", xml)]));
    let entries = ingest(&root, &[input], false).await.unwrap();
    let body = read_entry(&root, &entries[0]);
    assert!(body.contains("第一段"));
    assert!(body.contains("第二段 & 说明"));
    assert!(
        body.contains("第一段\n") || body.contains("第一段\n\n"),
        "段落之间应保留换行"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// PPTX：按 slide 序号抽 `<a:t>`，页与页之间加标题。
#[tokio::test]
async fn ingest_pptx_reads_slides_in_order() {
    let root = temp_workspace("pptx");
    let slide = |text: &str| {
        format!(
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
                 <p:cSld><p:spTree><p:sp><p:txBody>
                   <a:p><a:r><a:t>{text}</a:t></a:r></a:p>
                 </p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
        )
    };
    let (input, _) = file_input(
        &root,
        "课件.pptx",
        &zip_of(&[
            ("ppt/slides/slide2.xml", &slide("第二页")),
            ("ppt/slides/slide1.xml", &slide("第一页")),
        ]),
    );
    let entries = ingest(&root, &[input], false).await.unwrap();
    let body = read_entry(&root, &entries[0]);
    let first = body.find("第一页").unwrap();
    let second = body.find("第二页").unwrap();
    assert!(first < second, "幻灯片应按序号排列");
    assert!(body.contains("## 第 1 页"));
    let _ = std::fs::remove_dir_all(root);
}

/// EPUB：zip 内的 HTML 正文按文件名顺序拼接。
#[tokio::test]
async fn ingest_epub_reads_html_content() {
    let root = temp_workspace("epub");
    let (input, _) = file_input(
        &root,
        "书.epub",
        &zip_of(&[
            (
                "OEBPS/ch1.xhtml",
                "<html><body><p>第一章正文</p></body></html>",
            ),
            (
                "OEBPS/ch2.xhtml",
                "<html><body><p>第二章正文</p></body></html>",
            ),
        ]),
    );
    let entries = ingest(&root, &[input], false).await.unwrap();
    let body = read_entry(&root, &entries[0]);
    assert!(body.contains("第一章正文"));
    assert!(body.contains("第二章正文"));
    let first = body.find("第一章正文").unwrap();
    let second = body.find("第二章正文").unwrap();
    assert!(first < second);
    let _ = std::fs::remove_dir_all(root);
}

/// 图片：本机没有 OCR 时明确标不可读，但仍保存原图。
#[tokio::test]
async fn image_without_ocr_is_marked_unreadable() {
    let root = temp_workspace("image");
    let (input, _) = file_input(&root, "截图.png", b"\x89PNG\r\n\x1a\nnot really png");
    let entries = ingest(&root, &[input], false).await.unwrap();
    assert!(!entries[0].readable);
    assert_eq!(entries[0].kind, "image");
    let note = entries[0].note.as_deref().unwrap_or("");
    assert!(note.contains("不能读取"), "{note}");
    assert!(root.join("references/media/01-截图-png.png").exists());
    let _ = std::fs::remove_dir_all(root);
}

/// 视频：本地文件只登记说明，不假装读过。
#[tokio::test]
async fn local_video_is_registered_without_transcript() {
    let root = temp_workspace("video");
    let (input, _) = file_input(&root, "课程录像.mp4", b"fake video bytes");
    let entries = ingest(&root, &[input], false).await.unwrap();
    assert!(!entries[0].readable);
    assert_eq!(entries[0].kind, "video");
    let note = entries[0].note.as_deref().unwrap_or("");
    assert!(note.contains("没有语音转写"), "{note}");
    let _ = std::fs::remove_dir_all(root);
}

/// 不支持的类型直接报错（不静默跳过）。
#[tokio::test]
async fn unsupported_extension_is_rejected() {
    let root = temp_workspace("unsupported");
    let (input, _) = file_input(&root, "程序.exe", b"MZ");
    let error = ingest(&root, &[input], false).await.unwrap_err();
    assert!(error.contains("暂不支持"), "{error}");
    let _ = std::fs::remove_dir_all(root);
}

/// 空正文（例如伪装成文本的二进制）报错。
#[tokio::test]
async fn empty_text_is_rejected() {
    let root = temp_workspace("empty");
    let (input, _) = file_input(&root, "empty.md", b"   \n\n  ");
    let error = ingest(&root, &[input], false).await.unwrap_err();
    assert!(error.contains("没有抽取出可读文字"), "{error}");
    let _ = std::fs::remove_dir_all(root);
}

/// 抽取器本身：标题取原文件名，超长正文标记截断。
#[test]
fn extract_marks_truncation() {
    let root = temp_workspace("truncate");
    let path = root.join("long.txt");
    std::fs::write(&path, "字".repeat(super::types::MAX_REFERENCE_CHARS + 10)).unwrap();
    let extracted = extract(&path).unwrap();
    assert!(extracted.truncated);
    assert!(extracted.text.contains("已截断"));
    let _ = std::fs::remove_dir_all(root);
}

/// 文本工具本身的截断口径。
#[test]
fn text_truncate_keeps_utf8_boundary() {
    let (text, truncated) = super::text::truncate("数学".repeat(10), 5);
    assert!(truncated);
    assert!(text.starts_with("数学数学数"));
    assert!(text.contains("已截断"));
}
