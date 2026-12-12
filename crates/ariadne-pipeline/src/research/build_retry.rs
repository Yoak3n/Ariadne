//! 构建阶段的「打回重做」：校验不过不直接放弃，把违规清单回给模型再试一版。
//!
//! 为什么需要：图谱是一整块提交的——JSON 解析、结构校验、证据门槛任一不过，
//! 整块都不落库；如果只跑一轮，模型一次格式失误就丢掉整个构建阶段（实见：
//! 8 个根节点 / 30 个一级分支，39 个节点全丢）。
//!
//! 有界：初次 + 至多 [`MAX_BUILD_ATTEMPTS`] - 1 次打回；每次打回都把违规清单
//! 原样回给模型（失败原因不进 system 段，只进任务消息）。

use std::sync::Arc;

use cos::agent::Agent;

use ariadne_agent::domain::{EvidenceStore, GraphStore};

use super::build::{handle_build, BuildOutcome};
use super::references::ReferenceEntry;
use super::settle::fetchable_urls;
use super::turn::{run_stage_message, run_stage_once, StageContext, StageSink};
use crate::db::GraphInsert;
use crate::run::{emit_note, Stage};

/// 构建阶段最多提交几版（初次 + 打回重做）。到顶仍不过才放弃。
pub(super) const MAX_BUILD_ATTEMPTS: u32 = 3;

/// 构建阶段：跑一轮 → 校验 → 不过就打回重做（有界）。
pub(super) async fn run_build_stage(
    agent: &Arc<dyn Agent>,
    sink: &StageSink<'_>,
    stage: Stage,
    ctx: &StageContext<'_>,
    evidence: &EvidenceStore,
    digest: &str,
    graph_store: &GraphStore,
) -> Option<GraphInsert> {
    let id = stage.id();
    let primary = super::textbook::primary(ctx.references);
    let primary_fingerprint = primary.map(|entry| entry.content_hash.as_str());
    let mut redo: Option<String> = None;
    for attempt in 1..=MAX_BUILD_ATTEMPTS {
        match &redo {
            None => {
                // 每轮都按当前台账重算可引用来源（打回轮可能又抓了新页）。
                let fetched_urls = fetchable_urls(sink.db, sink.domain_id, evidence);
                run_stage_once(agent, sink, stage, &fetched_urls, ctx, digest).await;
            }
            Some(hint) => {
                run_stage_message(agent, sink, id, hint.clone()).await;
            }
        }
        let fetched = evidence.list();
        let event_seq = sink.event_seq();
        match handle_build(
            sink.db,
            sink.domain_id,
            graph_store,
            &event_seq,
            &fetched,
            primary_fingerprint,
        ) {
            BuildOutcome::Inserted(insert) => return Some(insert),
            // 落库 IO 失败：重做图谱没有意义，直接收束。
            BuildOutcome::Failed => return None,
            BuildOutcome::Rejected { kind, reasons } => {
                if attempt >= MAX_BUILD_ATTEMPTS {
                    emit_note(
                        id,
                        format!("图谱连续 {MAX_BUILD_ATTEMPTS} 版未通过（{kind}），本 run 不落库"),
                    );
                    return None;
                }
                emit_note(
                    id,
                    format!(
                        "图谱未通过（{kind}），打回重做（第 {attempt} 版失败；还剩 {} 次）",
                        MAX_BUILD_ATTEMPTS - attempt
                    ),
                );
                redo = Some(redo_message(kind, &reasons, primary));
            }
        }
    }
    None
}

/// 打回消息：只回违规清单与重交要求（完整历史仍在会话里，模型看得见上一版）。
fn redo_message(kind: &str, reasons: &[String], primary: Option<&ReferenceEntry>) -> String {
    let list = reasons
        .iter()
        .map(|reason| format!("- {reason}"))
        .collect::<Vec<_>>()
        .join("\n");
    let textbook = primary
        .map(|entry| {
            format!(
                "\n教材模式：主教材《{}》指纹={}——每个非根节点都要在 `sources[]` 里引用它，\
                 并写 `{{\"id\":\"Sx\",\"locator\":\"第 X 章 / 节标题\"}}`；缺 locator 的节点会被拒收。",
                entry.title, entry.content_hash
            )
        })
        .unwrap_or_default();
    format!(
        "上一版图谱未通过工具层校验（{kind}），整块未落库。违规清单：\n{list}\n\n\
         请逐条修复后用 `submit_graph` **重新提交完整图谱**（可以分批；上一版已清空），\
         全部提交后调用 `finish_graph` 收尾。不要只交补丁，也不要省略节点或字段。\
         结构要求：恰好 1 个领域总根节点；一级分支 5–8 个且全部挂在总根下；\
         默认 3 层，需要时最多 5 层；声明 depth 与父链一致（节点总数按内容需要，不设上限）。\
         标【锚定依据】的 URL 必须逐字取自已真抓来源清单，或指纹逐字对得上用户提供的可读资料；\
         拿不出就降级，不要硬标【锚定】。{textbook}"
    )
}
