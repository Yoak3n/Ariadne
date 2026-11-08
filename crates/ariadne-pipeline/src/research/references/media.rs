//! 图片 / 视频的尽力解析：能 OCR / 抓字幕就抽文本，不能就写清楚「读不到什么」。
//!
//! 这一层刻意**不假装读过**：没有 OCR 的图片、没有字幕的视频只登记元信息与说明，
//! 索引里标 `不可读`，agent 不能拿它当【锚定依据】。本机装了 `tesseract` / `yt-dlp`
//! 时自动启用；没有就退回说明，不把整轮生成拖垮。

use std::path::{Path, PathBuf};
use std::process::Command;

/// 图片 OCR：优先中英双语，失败再退回默认语言；工具不在场返回 `None`。
pub(super) fn ocr_image(path: &Path) -> Option<String> {
    let bilingual = Command::new("tesseract")
        .arg(path)
        .arg("stdout")
        .args(["-l", "chi_sim+eng"])
        .output()
        .ok();
    let text = bilingual
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            Command::new("tesseract")
                .arg(path)
                .arg("stdout")
                .output()
                .ok()
                .filter(|output| output.status.success())
                .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
                .filter(|text| !text.trim().is_empty())
        })?;
    Some(text.trim().to_string())
}

/// 图片不可读时的说明。
pub(super) fn image_note(path: &Path) -> String {
    let size = std::fs::metadata(path)
        .map(|meta| meta.len())
        .unwrap_or_default();
    format!(
        "图片资料（{}，{} 字节）。没有从图片里抽出文字（未安装 tesseract OCR，\
         或图片本身没有可识别文字）；agent 不能读取图片内容，只能看到文件名与这条说明。\
         **不要**据此声称看过图，也不要把它当【锚定】来源。",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("未命名"),
        size
    )
}

/// 在线视频：尝试用 `yt-dlp` 抓自动字幕 / 字幕；没有工具或没有字幕就返回 `None`。
pub(super) fn video_subtitles(url: &str, dir: &Path) -> Option<String> {
    let template = dir.join("%(id)s");
    let output = Command::new("yt-dlp")
        .args([
            "--skip-download",
            "--write-subs",
            "--write-auto-subs",
            "--sub-langs",
            "zh-Hans,zh,en.*",
            "--sub-format",
            "vtt",
            "-o",
        ])
        .arg(template.as_os_str())
        .arg(url)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut texts = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("vtt"))
        {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                let text = strip_vtt(&raw);
                if !text.is_empty() {
                    texts.push(text);
                }
            }
        }
    }
    if texts.is_empty() {
        None
    } else {
        Some(texts.join("\n\n"))
    }
}

/// 本地视频：当前没有语音转写能力，只说明清楚。
pub(super) fn local_video_note(path: &Path) -> String {
    let size = std::fs::metadata(path)
        .map(|meta| meta.len())
        .unwrap_or_default();
    format!(
        "本地视频（{}，{} 字节）。当前没有语音转写能力，agent 不能读取视频内容；\
         只能看到文件名与这条说明。**不要**据此声称看过视频，也不要把它当【锚定】来源。",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("未命名"),
        size
    )
}

/// 在线视频没有字幕时的说明（页面标题/简介若抓到，仍可作为网页资料参考）。
pub(super) fn online_video_note(url: &str, has_page_text: bool) -> String {
    if has_page_text {
        format!(
            "在线视频（{url}）。已抓取页面标题 / 简介（见正文），但没有可用字幕，agent 读不到视频内容；\
             页面简介可以当普通网页资料参考，**视频内容本身不能**当【锚定】依据。"
        )
    } else {
        format!(
            "在线视频（{url}）。没有可用的字幕提取工具，也没有抓到页面正文；\
             agent 读不到视频内容，不要据此声称看过。"
        )
    }
}

/// VTT → 纯文本：去掉头、时间轴、cue 编号与连续重复行。
fn strip_vtt(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.eq_ignore_ascii_case("WEBVTT")
            || line.contains("-->")
            || line.chars().all(|ch| ch.is_ascii_digit() || ch == '-')
        {
            continue;
        }
        if lines.last().is_some_and(|last| last == line) {
            continue;
        }
        lines.push(line.to_string());
    }
    lines.join("\n")
}

/// 工作区媒体目录。
pub(super) fn media_dir(workspace: &Path) -> PathBuf {
    workspace.join("references").join("media")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_vtt_removes_timestamps_and_duplicates() {
        let raw = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n你好\n\n00:00:02.000 --> 00:00:03.000\n你好\n世界\n";
        assert_eq!(strip_vtt(raw), "你好\n世界");
    }

    #[test]
    fn missing_ocr_tool_returns_none_not_error() {
        // 本机没有 tesseract 时返回 None；有 tesseract 时对一个不存在的文件也返回 None。
        assert!(ocr_image(Path::new("/definitely/not/a/real/image.png")).is_none());
    }
}
