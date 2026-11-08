//! 课程名：消歧阶段的收尾（催一次 / 兜底）与用户资料的 URL 识别。
//!
//! 从 `run.rs` 拆出，只搬位置不改流程：主流程仍然在消歧阶段结束后调用
//! [`resolve_course_title`]，把 agent 推断的名字写进 `domain.title`。

use std::sync::Arc;

use ariadne_agent::domain::{validate_course_title, CourseTitleStore, MAX_COURSE_TITLE_CHARS};
use cos::agent::Agent;

use super::turn::{run_stage_message, StageSink};
use crate::db::StateDb;
use crate::run::emit_note;

/// 用户资料的来源若是 http(s)（网页 / 在线视频），落 source 时保留 URL。
pub(super) fn http_source(source: &str) -> Option<String> {
    let lower = source.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")).then(|| source.to_string())
}

/// 消歧阶段推断的课程名；没收到就催一次，仍没有用需求首行兜底。
pub(super) async fn resolve_course_title(
    agent: &Arc<dyn Agent>,
    sink: &StageSink<'_>,
    db: &StateDb,
    domain_id: &str,
    request: &str,
    store: &CourseTitleStore,
) -> Result<String, cos::AppError> {
    let title = match store.take() {
        Some(title) => title,
        None => {
            emit_note("disambiguate", "未收到课程名，催促一次");
            let _ = run_stage_message(
                agent,
                sink,
                "disambiguate",
                "还没收到课程名：请现在调用 submit_course_title，提交一个 2–24 字的课程名\
                 （从用户需求和参考资料总结，像领域名，不要照抄整段需求）。"
                    .to_string(),
            )
            .await;
            store
                .take()
                .unwrap_or_else(|| fallback_course_title(request))
        }
    };
    for rejection in store.take_rejections() {
        emit_note("disambiguate", format!("课程名拒收: {rejection}"));
    }
    db.set_domain_title(domain_id, &title)
        .map_err(cos::AppError::Other)?;
    emit_note("disambiguate", format!("课程名：{title}"));
    Ok(title)
}

/// 兜底课程名：需求首行、截到上限；太短或没有文字就用「未命名课程」。
pub(super) fn fallback_course_title(request: &str) -> String {
    let line = request
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("未命名课程");
    let title: String = line.chars().take(MAX_COURSE_TITLE_CHARS).collect();
    validate_course_title(&title).unwrap_or_else(|_| "未命名课程".to_string())
}
