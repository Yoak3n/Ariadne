/**
 * 主线课程推进的三个动作：开始某节 / 下一节 / 重试本节。
 *
 * 从 `useChatLine` 拆出来（那里把聊天、术语追问与课程推进混在一起，超了硬限）。
 * 本文件只负责「跑一条 section 命令 + 轮末收尾」；会话树、实时增量、错误提示
 * 仍由 `useChatLine` 持有，经依赖注入传进来。
 */

import type { Ref } from "vue";

import { sectionNext, sectionRetry, sectionStart } from "../../../shared/api/learning";
import type { ChatTurn, SectionTurn } from "../../../shared/types";
import type { Sediment } from "../lib/sediment";

/** 课程推进动作需要的上下文（都由 `useChatLine` 提供）。 */
export interface SectionActionsDeps {
  /** 当前领域名。 */
  domain: () => string | null;
  /** 一轮进行中（长耗时，UI 要禁用输入）。 */
  chatting: Ref<boolean>;
  /** 生成期间用户在翻看别的卡片（轮末不抢选中）。 */
  reviewing: Ref<boolean>;
  /** 正在**原地重试**的那张主干轮卡 id（画布把失败卡就地显示成生成中）。 */
  retryingTurn: Ref<string | null>;
  /** 最近一条主干轮卡的 id（重试用）。 */
  lastTrunkTurnId: () => string | null;
  /** 最近一次切节的收束正文。 */
  converge: Ref<string | null>;
  sediment: Ref<Sediment | null>;
  warning: Ref<string | null>;
  /** 清空等待期间的实时显示（开跑 / 轮末共用）。 */
  resetLive: () => void;
  loadSessionTree: () => Promise<void>;
  focusLastTurn: (chat: ChatTurn) => void;
  onError: (message: string | null) => void;
  onSediment: () => Promise<void>;
}

export function useSectionActions(deps: SectionActionsDeps) {
  /**
   * 跑一条 section 命令：后端收束/开讲 → 轮末刷新会话树并聚焦新轮。
   *
   * `inPlaceTurn` 给出时，这一轮是**原地续跑**既有卡（不新占一格）；画布据此把
   * 那张失败卡就地显示成生成中。
   */
  async function runSection(
    command: () => Promise<SectionTurn>,
    inPlaceTurn: string | null = null,
  ): Promise<void> {
    const domain = deps.domain();
    if (!domain || deps.chatting.value) return;
    deps.reviewing.value = false;
    deps.retryingTurn.value = inPlaceTurn;
    deps.chatting.value = true;
    deps.resetLive();
    deps.onError(null);
    deps.sediment.value = null;
    deps.warning.value = null;
    try {
      const turn = await command();
      deps.converge.value = turn.converge;
      await deps.onSediment();
      await deps.loadSessionTree();
      // 用户翻看别的卡片时不抢选中；新卡片照样落在画布上
      if (!deps.reviewing.value) deps.focusLastTurn(turn.chat);
    } catch (e) {
      deps.onError(String(e));
    } finally {
      // 增量只是等待期间的显示：真卡片已经进了投影，这份拼接就该退场
      deps.resetLive();
      deps.reviewing.value = false;
      deps.retryingTurn.value = null;
      deps.chatting.value = false;
    }
  }

  /** 开始学习某个节点（在主线开讲该节）。 */
  async function startSection(nodeId: string): Promise<void> {
    await runSection(() => sectionStart(deps.domain() ?? "", nodeId));
  }

  /** 推进到下一节（按阅读序；到末端由后端报「已是最后一节」）。 */
  async function nextSection(): Promise<void> {
    await runSection(() => sectionNext(deps.domain() ?? ""));
  }

  /**
   * 重试当前这一节：**原地续跑**失败的那一轮（失败卡上的「重试本节」）。
   *
   * 后端摘掉会话尾部 `turn/end`，驱动器按同一个轮号补完——同一张卡从失败变完成，
   * 不新长一张；这一轮已经查过的资料还在上下文里。
   */
  async function retrySection(): Promise<void> {
    await runSection(
      () => sectionRetry(deps.domain() ?? ""),
      deps.lastTrunkTurnId(),
    );
  }

  return { startSection, nextSection, retrySection };
}
