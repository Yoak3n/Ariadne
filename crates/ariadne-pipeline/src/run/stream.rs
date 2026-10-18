//! 运行期的实时出口：正文增量 + 换节阶段进度（桌面端据此逐字上屏、显示收束到第几层）。
//!
//! 为什么包一层 adapter 而不是改驱动器：三条线的适配器都从 [`crate::run::LlmSettings`]
//! 出，「开流 + 转出」只在这一处生效；驱动器照旧只消费分片、逐条入会话日志，
//! 不需要知道有没有人在看。`sink` 为 `None` 时整层不存在（CLI 与线① 行为不变，
//! 只是分片由整段变成逐条——驱动器本来就逐条入账，合并规则也在那里）。
//!
//! 生成期的**过程活动**（推理增量 / 工具往返）是另一个出口，见 [`super::activity`]。

use std::sync::Arc;

use cos::llm::{ChunkDelta, InputContent, LlmAdapter, LlmRequest, LlmStream};
use futures::StreamExt;

use super::activity::{Activity, ActivitySink};

/// 正文增量出口：模型每吐一段正文回调一次。
///
/// 用 `Fn` 回调而不是 channel：调用方（桌面端）要的就是「顺手发个事件」，
/// 每个分片同步转出去，不必再自己起一条转发任务。`Send + Sync` 是它在
/// LLM 后台任务里被调用的前提。
pub type DeltaSink = Arc<dyn Fn(&str) + Send + Sync>;

/// 阶段进度出口：换节的每一级提炼开始时回调一次。
pub type PhaseSink = Arc<dyn Fn(&SectionPhase) + Send + Sync>;

/// 换节流程的实时阶段（前端据此显示「摘要收到第几层了」）。
///
/// 收束是**从叶往干逐级**做的（见 [`crate::chat::converge`]）：第 1 层是最深的那层支线，
/// 第 `total` 层是主干。生成阶段只有一个（不分层），所以不带层号。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum SectionPhase {
    /// 逐级提炼中。
    Converge {
        /// 第几层（1 起；1 = 最深的那一层）。
        level: usize,
        /// 共几层（收束点数 + 干级）。
        total: usize,
        /// 这一层收束点的名字（支线标签；干级是「主干」）。
        label: String,
        /// 是不是干级（最后一级）。
        trunk: bool,
    },
    /// 收束完成，这一节开始生成。
    Generate,
}

impl SectionPhase {
    /// 序列化为端上消费的一行 JSON（同 [`crate::run::PipelineEvent::to_line`] 的口径）。
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).expect("阶段可序列化")
    }
}

/// 给出口发一条阶段；没出口就什么都不做（CLI 传 `None`）。
pub fn emit_phase(sink: Option<&PhaseSink>, phase: SectionPhase) {
    if let Some(sink) = sink {
        sink(&phase);
    }
}

/// 把 [`DeltaSink`] 接到任一 adapter 上：`ChunkDelta::Text` 逐个转给 `sink`、
/// `ChunkDelta::Thinking` 逐个转给 `activity`（等待期上屏），其余原样透传。
///
/// 两个出口都可缺省（`None` = 那个口子不存在）；转出是**旁路**，不改变分片本身——
/// 驱动器照旧逐条入会话日志、按自己的规则合并。
pub struct TeeAdapter {
    inner: Arc<dyn LlmAdapter>,
    sink: Option<DeltaSink>,
    activity: Option<ActivitySink>,
}

impl TeeAdapter {
    /// 包住一个适配器，把它的正文 / 推理增量分别转给两个出口。
    pub fn new(
        inner: Arc<dyn LlmAdapter>,
        sink: Option<DeltaSink>,
        activity: Option<ActivitySink>,
    ) -> Self {
        Self {
            inner,
            sink,
            activity,
        }
    }
}

impl LlmAdapter for TeeAdapter {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn input_content(&self) -> &[InputContent] {
        self.inner.input_content()
    }

    fn stream(&self, request: &LlmRequest) -> LlmStream {
        let sink = self.sink.clone();
        let activity = self.activity.clone();
        Box::pin(self.inner.stream(request).map(move |item| {
            if let Ok(chunk) = &item {
                match &chunk.delta {
                    ChunkDelta::Text { text } => {
                        if let (Some(sink), false) = (&sink, text.is_empty()) {
                            sink(text.as_str());
                        }
                    }
                    ChunkDelta::Thinking { text } => {
                        if let (Some(activity), false) = (&activity, text.is_empty()) {
                            activity(&Activity::Thinking { text: text.clone() });
                        }
                    }
                    // 工具调用与终结分片照旧只交给驱动器，转出层不碰
                    ChunkDelta::ToolUse { .. } | ChunkDelta::Finish { .. } => {}
                }
            }
            item
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::llm::StreamChunk;
    use std::sync::Mutex;

    /// 只会按脚本吐分片的假适配器（不联网）。
    struct ScriptedAdapter(Vec<StreamChunk>);

    impl LlmAdapter for ScriptedAdapter {
        fn id(&self) -> &str {
            "scripted"
        }

        fn stream(&self, _request: &LlmRequest) -> LlmStream {
            let chunks = self.0.clone();
            Box::pin(futures::stream::iter(chunks.into_iter().map(Ok)))
        }
    }

    /// 正文增量转给 sink，同时分片本身一个不少地透传给驱动器。
    #[tokio::test]
    async fn tee_forwards_text_and_passes_chunks_through() {
        let seen = Arc::new(Mutex::new(String::new()));
        let sink_seen = seen.clone();
        let sink: DeltaSink = Arc::new(move |text: &str| {
            sink_seen.lock().unwrap().push_str(text);
        });
        let inner = Arc::new(ScriptedAdapter(vec![
            StreamChunk::text("你"),
            StreamChunk::text("好"),
        ]));
        let adapter = TeeAdapter::new(inner, Some(sink), None);
        let request = LlmRequest {
            system: None,
            messages: Vec::new(),
            tools: Vec::new(),
        };

        let mut stream = adapter.stream(&request);
        let mut forwarded = Vec::new();
        while let Some(item) = stream.next().await {
            if let Ok(chunk) = item {
                if let ChunkDelta::Text { text } = chunk.delta {
                    forwarded.push(text);
                }
            }
        }

        assert_eq!(forwarded, vec!["你", "好"], "分片照旧透传");
        assert_eq!(&*seen.lock().unwrap(), "你好", "同一批增量也到了 sink");
    }

    /// 推理增量转给 activity（等待期上屏），分片同样透传；正文不出现在 activity 里。
    #[tokio::test]
    async fn tee_forwards_thinking_to_activity() {
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let activity_seen = seen.clone();
        let activity: ActivitySink = Arc::new(move |item: &Activity| {
            if let Activity::Thinking { text } = item {
                activity_seen.lock().unwrap().push(text.clone());
            }
        });
        let thinking = |text: &str| StreamChunk {
            delta: ChunkDelta::Thinking {
                text: text.to_string(),
            },
            usage: None,
        };
        let inner = Arc::new(ScriptedAdapter(vec![
            thinking("先看看"),
            StreamChunk::text("正文"),
            thinking("再落卡"),
        ]));
        let adapter = TeeAdapter::new(inner, None, Some(activity));
        let request = LlmRequest {
            system: None,
            messages: Vec::new(),
            tools: Vec::new(),
        };

        let mut stream = adapter.stream(&request);
        let mut forwarded = 0;
        while let Some(item) = stream.next().await {
            if item.is_ok() {
                forwarded += 1;
            }
        }

        assert_eq!(forwarded, 3, "分片一个不少地透传");
        assert_eq!(
            &*seen.lock().unwrap(),
            &["先看看".to_string(), "再落卡".to_string()],
            "推理增量按序到 activity，正文不进"
        );
    }

    /// 事件形状防漂移：前端 `lib/phase.ts::parsePhase` 就按这几个键解析。
    #[test]
    fn phase_line_keeps_the_wire_shape() {
        let line = SectionPhase::Converge {
            level: 2,
            total: 4,
            label: "追问一".to_string(),
            trunk: false,
        }
        .to_line();
        for key in [
            "\"stage\":\"converge\"",
            "\"level\":2",
            "\"total\":4",
            "\"label\":\"追问一\"",
            "\"trunk\":false",
        ] {
            assert!(line.contains(key), "缺 {key}：{line}");
        }
        assert_eq!(
            SectionPhase::Generate.to_line(),
            "{\"stage\":\"generate\"}",
            "生成阶段不带层号"
        );
    }
}
