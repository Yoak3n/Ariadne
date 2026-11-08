//! `submit_course_title`：把「用户学习需求 + 参考资料」总结成课程名。
//!
//! 用户的输入是**需求提示词**，不是领域名；真正显示在课程列表 / 侧栏里的名字由
//! 生成线在消歧阶段推断。门槛在工具层：长度、换行、必须有文字/数字，违规拒收并留痕。

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use cos::core::Context;
use cos::session::ToolError;
use cos::tools::{Tool, ToolOutcome, ToolRun};

/// 课程名最短字数。
pub const MIN_COURSE_TITLE_CHARS: usize = 2;
/// 课程名最长字数。
pub const MAX_COURSE_TITLE_CHARS: usize = 24;

/// 校验课程名：去首尾空白；2–24 字；不收换行 / 控制字符；至少一个文字或数字。
pub fn validate_course_title(raw: &str) -> Result<String, String> {
    let title = raw.trim();
    let count = title.chars().count();
    if !(MIN_COURSE_TITLE_CHARS..=MAX_COURSE_TITLE_CHARS).contains(&count) {
        return Err(format!(
            "课程名要 {MIN_COURSE_TITLE_CHARS}–{MAX_COURSE_TITLE_CHARS} 字，收到 {count} 字"
        ));
    }
    if title.chars().any(char::is_control) {
        return Err("课程名不能含换行或控制字符".to_string());
    }
    if !title.chars().any(char::is_alphanumeric) {
        return Err("课程名至少要有一个文字或数字".to_string());
    }
    Ok(title.to_string())
}

/// 本轮课程名收集（工具写、编排层读）。
#[derive(Default)]
pub struct CourseTitleStore {
    title: Mutex<Option<String>>,
    rejections: Mutex<Vec<String>>,
}

impl CourseTitleStore {
    /// 新建空仓储。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记下一次提交（同轮后来的覆盖先前的）。
    pub fn submit(&self, title: String) {
        *self.title.lock().unwrap() = Some(title);
    }

    /// 取走课程名（编排层落库用；take 语义防重复上报）。
    pub fn take(&self) -> Option<String> {
        self.title.lock().unwrap().take()
    }

    /// 拒收留痕。
    pub fn record_rejection(&self, message: impl Into<String>) {
        self.rejections.lock().unwrap().push(message.into());
    }

    /// 取走全部拒收记录。
    pub fn take_rejections(&self) -> Vec<String> {
        self.rejections.lock().unwrap().drain(..).collect()
    }
}

/// `submit_course_title` 工具。
pub struct SubmitCourseTitleTool {
    store: Arc<CourseTitleStore>,
}

impl SubmitCourseTitleTool {
    /// 以本轮仓储建工具。
    pub fn new(store: Arc<CourseTitleStore>) -> Self {
        Self { store }
    }
}

fn tool_error(code: &str, message: impl Into<String>) -> ToolOutcome {
    ToolOutcome::error(
        message.into(),
        ToolError {
            name: "course_title".into(),
            code: code.into(),
        },
    )
}

impl Tool for SubmitCourseTitleTool {
    fn name(&self) -> &'static str {
        "submit_course_title"
    }

    fn description(&self) -> &'static str {
        "提交你从用户学习需求和参考资料中总结出的课程名（2–24 字，像领域名，\
         如「Python 异步编程」）。不要照抄整段需求，不要带换行；\
         课程列表和侧栏会显示这个名字。"
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "课程名（2–24 字）" }
            },
            "required": ["title"]
        })
    }

    fn execute(
        &self,
        _ctx: &Context,
        run: &ToolRun,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<ToolOutcome, ToolError>> + Send + 'static>>
    {
        let store = self.store.clone();
        let arguments = run.arguments.clone();
        Box::pin(async move {
            let Some(raw) = arguments.get("title").and_then(|value| value.as_str()) else {
                store.record_rejection("缺少 title");
                return Ok(tool_error("BAD_TITLE", "缺少参数 title"));
            };
            let title = match validate_course_title(raw) {
                Ok(title) => title,
                Err(message) => {
                    store.record_rejection(message.clone());
                    return Ok(tool_error("BAD_TITLE", message));
                }
            };
            store.submit(title.clone());
            Ok(ToolOutcome::ok(format!("课程名已提交：{title}")))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_domain_like_titles() {
        assert_eq!(
            validate_course_title("  Python 异步编程 ").unwrap(),
            "Python 异步编程"
        );
        assert_eq!(validate_course_title("线性代数").unwrap(), "线性代数");
        assert_eq!(validate_course_title("C++").unwrap(), "C++");
    }

    #[test]
    fn rejects_empty_short_long_and_multiline() {
        assert!(validate_course_title("").is_err());
        assert!(validate_course_title("R").is_err(), "至少 2 字");
        assert!(validate_course_title("很".repeat(25).as_str()).is_err());
        assert!(validate_course_title("Python\n异步").is_err());
        assert!(validate_course_title("!!!").is_err());
    }

    #[test]
    fn store_take_is_drain() {
        let store = CourseTitleStore::new();
        store.submit("Python 异步编程".into());
        assert_eq!(store.take().as_deref(), Some("Python 异步编程"));
        assert!(store.take().is_none());
    }
}
