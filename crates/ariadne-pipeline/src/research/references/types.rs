//! 用户参考资料的数据形状与上限。
//!
//! 清单是**续跑的事实源**：正文/笔记落在工作区 `references/`，这份清单记录
//! 「用户给的材料 → 抽取后的正文路径 → 内容指纹 → 是否可读」。续跑不要求用户重新选择。

use serde::{Deserialize, Serialize};

/// 参考资料清单文件名（工作区 `references/` 下）。
pub(crate) const MANIFEST_FILE: &str = "manifest.json";

/// 资料索引文件名（工作区 `references/` 下；agent 先读它，再按需读正文）。
pub(crate) const INDEX_FILE: &str = "index.md";

/// 单份参考资料抽取正文上限（字符）。超过只保留前段，清单标 `truncated`。
pub(crate) const MAX_REFERENCE_CHARS: usize = 2_000_000;

/// 单份原始文件大小上限（字节）。
pub(crate) const MAX_REFERENCE_BYTES: u64 = 64 * 1024 * 1024;

/// 一次最多接受的参考资料份数。
pub(crate) const MAX_REFERENCES: usize = 50;

/// 用户传入的一份资料（IPC / CLI 的输入形状）。
///
/// `kind`：
/// - `file`：`value` 是本地文件绝对路径；
/// - `url`：`value` 是 http(s) 地址（网页 / 在线视频页面均可）；
/// - `text`：`value` 是用户直接粘贴的长文本。
#[derive(Debug, Clone, Deserialize)]
pub struct ReferenceInput {
    /// 输入类型（file / url / text）。
    pub kind: String,
    /// 文件路径 / URL / 文本。
    pub value: String,
    /// 可选标题（粘贴文本的标题；文件与 URL 缺省用文件名 / 网页标题）。
    #[serde(default)]
    pub title: Option<String>,
    /// 主教材标记（最多一份；有它时线① 按它的章序建骨架）。
    #[serde(default)]
    pub primary: bool,
}

impl ReferenceInput {
    /// 校验类型并去掉文本首尾空白；非法类型返回面向用户的错误。
    pub fn normalized(&self) -> Result<Self, String> {
        let kind = self.kind.trim().to_ascii_lowercase();
        if !matches!(kind.as_str(), "file" | "url" | "text") {
            return Err(format!(
                "未知的资料类型「{}」（只支持 file / url / text）",
                self.kind
            ));
        }
        let value = self.value.trim().to_string();
        if value.is_empty() {
            return Err("资料内容为空".to_string());
        }
        if kind == "url" {
            let lower = value.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                return Err("网址要以 http:// 或 https:// 开头".to_string());
            }
        }
        Ok(Self {
            kind,
            value,
            title: self
                .title
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .map(str::to_string),
            primary: self.primary,
        })
    }
}

/// 参考资料索引项（manifest 一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReferenceEntry {
    /// 用户看到的标题（原文件名 / 网页标题 / 粘贴标题）。
    pub(crate) title: String,
    /// 原始来源（本地绝对路径或 URL），留痕用。
    pub(crate) source: String,
    /// agent 可读的文件：抽取后的正文，或媒体说明（相对工作区，如 `references/01-教材.md`）。
    pub(crate) file: String,
    /// 内容指纹（文本取正文，媒体取原始字节）。
    pub(crate) content_hash: String,
    /// 正文字符数（不可读媒体为 0）。
    pub(crate) chars: usize,
    /// 资料类型（text / markdown / html / pdf / docx / pptx / epub / url / image / video）。
    pub(crate) kind: String,
    /// 是否因超长被截断。
    #[serde(default)]
    pub(crate) truncated: bool,
    /// 正文开头片段（落 source 表的人工眼验字段，≤200 字）。
    #[serde(default)]
    pub(crate) snippet: String,
    /// 较长的开头预览（索引 / 用户意图判断用，≤600 字）。
    #[serde(default)]
    pub(crate) preview: String,
    /// agent 是否能读到正文（图片无 OCR / 视频无字幕时为 false）。
    #[serde(default)]
    pub(crate) readable: bool,
    /// 不可读或部分可读时的说明（为什么读不到、还能参考什么）。
    #[serde(default)]
    pub(crate) note: Option<String>,
    /// 主教材标记（最多一份；manifest 持久化，续跑不丢）。
    #[serde(default)]
    pub(crate) primary: bool,
}
