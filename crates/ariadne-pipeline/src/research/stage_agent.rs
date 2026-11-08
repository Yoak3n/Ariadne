//! 一阶段一组 agent 会话（阶段拆分）：装配、会话文件、收尾。
//!
//! 为什么拆：六阶段共用一个会话时，后一阶段每轮都要重放前面所有阶段的工具结果
//! （Python 首跑实测单轮输入从 2.3k 涨到 742k tokens）。阶段之间本来只靠落库产物
//! 交接（计划表 / `execution_res` / 图谱 / 分章规格 / 笔记工作区），会话不是契约，
//! 所以每个阶段从空会话开始；检索阶段再按 step 各开一个（步骤结果落
//! `research_step.execution_res`，下一步只看摘要）。
//!
//! 收尾（[`StageAgent::finish`]）仍走 `Assembled::finish()`：每个阶段把自己的会话
//! 落盘并做不变量校验；会话文件在 `sessions/<slug>/<label>.jsonl`。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cos::agent::Agent;
use cos::llm::LlmAdapter;
use futures::future::BoxFuture;

use crate::assemble::{assemble_agent, AgentSetup, AgentTools, Assembled};
use crate::run::{sessions_dir, Stage};

/// 一个阶段的 agent 与会话；`finish` 负责把本阶段会话落盘。
pub(super) struct StageAgent {
    agent: Arc<dyn Agent>,
    session_id: String,
    assembled: Option<Assembled>,
}

impl StageAgent {
    fn new(assembled: Assembled, session_id: String) -> Self {
        let agent = assembled.agent.clone();
        Self {
            agent,
            session_id,
            assembled: Some(assembled),
        }
    }

    /// 本阶段的 agent（工具轨迹 / 会话都在它身上）。
    pub(super) fn agent(&self) -> &Arc<dyn Agent> {
        &self.agent
    }

    /// 行为信号指针的前缀（`<session_id>#<seq>`）。
    pub(super) fn session_id(&self) -> &str {
        &self.session_id
    }

    /// 落盘本阶段会话 + 不变量校验；返回报告（测试桩没有装配，返回 `None`）。
    pub(super) async fn finish(self) -> Result<Option<cos::RunReport>, String> {
        match self.assembled {
            Some(assembled) => assembled.finish().await.map(Some),
            None => Ok(None),
        }
    }

    /// **测试专用**：只有一个现成 agent，不落会话（`run_investigate` 的单测用）。
    #[cfg(test)]
    pub(super) fn probe(agent: Arc<dyn Agent>, session_id: impl Into<String>) -> Self {
        Self {
            agent,
            session_id: session_id.into(),
            assembled: None,
        }
    }
}

/// 按需开一个阶段/步骤的 agent（生产实现是 [`StageAgents`]，测试可给固定 probe）。
pub(super) trait AgentOpener {
    /// 为 `stage` 开一个带 `label` 的新会话。
    fn open<'a>(
        &'a self,
        stage: Stage,
        label: &'a str,
    ) -> BoxFuture<'a, Result<StageAgent, String>>;
}

/// 阶段 agent 工厂：共享工具面与适配器，按阶段换提示词段、换会话文件。
pub(super) struct StageAgents {
    tools: AgentTools,
    adapter: Arc<dyn LlmAdapter>,
    model: String,
    max_tokens: u32,
    dir: PathBuf,
    prefix: String,
}

impl StageAgents {
    /// 建工厂：会话目录 `sessions/<slug>/`（不存在就建）。
    pub(super) fn new(
        work_dir: &str,
        slug: &str,
        tools: AgentTools,
        adapter: Arc<dyn LlmAdapter>,
        model: String,
        max_tokens: u32,
    ) -> Result<Self, String> {
        let dir = sessions_dir(Path::new(work_dir), slug);
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("创建阶段会话目录 {} 失败：{error}", dir.display()))?;
        Ok(Self {
            tools,
            adapter,
            model,
            max_tokens,
            dir,
            prefix: format!("gen-{slug}"),
        })
    }
}

impl AgentOpener for StageAgents {
    fn open<'a>(
        &'a self,
        stage: Stage,
        label: &'a str,
    ) -> BoxFuture<'a, Result<StageAgent, String>> {
        Box::pin(async move {
            let session_id = format!("{}-{label}", self.prefix);
            let session_path = self.dir.join(format!("{label}.jsonl"));
            let setup = AgentSetup {
                session_id: session_id.clone(),
                session_path: Some(session_path.display().to_string()),
                session: None,
                role: "gen".into(),
                sections: crate::prompts::stage_order(stage),
                // 按阶段收窄领域工具（通用 fs / web 工具保留）：构建阶段没有落卡/计划工具，
                // 模型不能先跑去干别的。
                tools: self.tools.domain_only(super::stages::domain_tools(stage)),
                model: self.model.clone(),
                max_tokens: self.max_tokens,
                write_nudge: None,
                adapter: self.adapter.clone(),
            };
            let (assembled, _tooling) = assemble_agent(setup).await?;
            Ok(StageAgent::new(assembled, session_id))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::{run_turn, UserMessage};
    use cos_test_support::{MockAdapter, MockReply};

    /// 拆分后的两个阶段各自一份会话文件；收尾时各自落盘（header id 也带阶段标签）。
    #[tokio::test]
    async fn stages_get_separate_sessions_and_files() {
        let root =
            std::env::temp_dir().join(format!("ariadne-stage-agents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let adapter = Arc::new(MockAdapter::new(
            "mock",
            vec![MockReply::text("ok-build"), MockReply::text("ok-spec")],
        ));
        let agents = StageAgents::new(
            root.to_str().unwrap(),
            "xv6",
            AgentTools::none(),
            adapter,
            "mock".into(),
            1024,
        )
        .unwrap();

        let build = agents.open(Stage::Build, "build").await.unwrap();
        assert_eq!(build.session_id(), "gen-xv6-build");
        assert_eq!(
            run_turn(build.agent(), UserMessage::new("hi"), None)
                .await
                .reply,
            "ok-build"
        );
        build.finish().await.unwrap();

        let spec = agents.open(Stage::Spec, "spec").await.unwrap();
        assert_eq!(spec.session_id(), "gen-xv6-spec");
        assert_eq!(
            run_turn(spec.agent(), UserMessage::new("hi"), None)
                .await
                .reply,
            "ok-spec"
        );
        spec.finish().await.unwrap();

        for (label, reply) in [("build", "ok-build"), ("spec", "ok-spec")] {
            let path = root
                .join("sessions")
                .join("xv6")
                .join(format!("{label}.jsonl"));
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(reply), "{label} 会话应落盘");
            assert!(
                text.contains(&format!("gen-xv6-{label}")),
                "{label} 会话 header 应带阶段标签"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
