/**
 * 线②交流线的状态与动作：会话树（分支 + 轮）+ 发一轮。
 *
 * 只通过注入的取值函数拿「库路径 / 当前领域」，自己不管领域列表与快照——
 * 那是学习状态读侧（`useLearningState`）的事。
 *
 * **对话正文不再放前端内存**（ADR-0008）：事实源是 `session.jsonl`，后端投影
 * （`learning_session_turns`）把每轮的用户消息、模型回复、结束状态一并给出来。
 * 所以重启应用正文还在——此前 `messages` 一刷新就丢。
 *
 * 支线的意义（设计 5.9）：追问不污染主干。折叠时写的一句话摘要才回流主干视野。
 */

import { computed, ref, shallowRef } from "vue";

import { chat, closeBranch, fetchSessionTurns, openBranch } from "../../../shared/api/learning";
import {
  branchOfNode,
  branchParentId,
  branchToParam,
  flattenBranches,
  flattenTurns,
  isBranchLive,
  TRUNK_ID,
} from "../lib/branch";
import type { ChatTurn, SessionNode } from "../../../shared/types";

/** 交流线的外部依赖（都由 `useLearningState` 注入）。 */
export interface ChatLineDeps {
  /** 传给 IPC 的库路径覆盖值（空 = 走默认）。 */
  dbParam: () => string | undefined;
  /** 当前领域名。 */
  domain: () => string | null;
  /** 一轮落库后刷新学习状态（沉淀回写左栏）。 */
  onSediment: () => Promise<void>;
  /** 回显/清除错误（`null` = 清除）。 */
  onError: (message: string | null) => void;
}

/** 最近一轮的沉淀计数（投影里没有这层信息，只能由本轮返回的 ChatTurn 带出）。 */
export interface Sediment {
  cards: number;
  pending: number;
  terms: number;
  rejections: number;
}

export function useChatLine(deps: ChatLineDeps) {
  /** 会话树（分支 + 轮；事实源 `session.jsonl`）。 */
  const sessionTree = shallowRef<SessionNode | null>(null);
  /** 一轮进行中（长耗时，UI 要禁用输入）。 */
  const chatting = ref(false);
  /** 画布上选中的节点（分支键或轮键；默认主干）。 */
  const selected = ref<string>(TRUNK_ID);
  /** 最近一轮的沉淀计数（一次性提示）。 */
  const sediment = ref<Sediment | null>(null);
  /** 会话日志读不动时的降级说明（后端带出来的，不静默）。 */
  const warning = ref<string | null>(null);

  /** 分支键 → 标签（正文块头行标归属用）。 */
  const branchLabels = computed<Record<string, string>>(() => {
    const map: Record<string, string> = {};
    for (const node of flattenBranches(sessionTree.value)) {
      if (node.id !== TRUNK_ID) map[node.id] = node.label;
    }
    return map;
  });

  /** 选中节点所在的分支键（轮节点归到它的分支）。 */
  const selectedBranch = computed<string>(() => {
    const tree = sessionTree.value;
    if (!tree) return TRUNK_ID;
    const hit = flattenBranches(tree).find((node) => node.id === selected.value);
    if (hit) return hit.id;
    const turn = flattenTurns(tree).find((node) => node.id === selected.value);
    return turn ? branchOfNode(turn) : TRUNK_ID;
  });

  /** 下一轮说在哪条支线（null = 主干）。 */
  const activeBranch = computed<string | null>(() => branchToParam(selectedBranch.value));

  /** 当前所在分支的显示名（主干 / 支线标签）。 */
  const activeBranchLabel = computed<string>(() => {
    const id = selectedBranch.value;
    if (id === TRUNK_ID) return "主干";
    return branchLabels.value[id] ?? id;
  });

  /** 载入会话树；读不动就当作没有会话（不该拖垮整个面板）。 */
  async function loadSessionTree(): Promise<void> {
    const domain = deps.domain();
    if (!domain) {
      sessionTree.value = null;
      return;
    }
    try {
      sessionTree.value = await fetchSessionTurns(deps.dbParam(), domain);
    } catch {
      sessionTree.value = null;
    }
  }

  /** 选中画布上的一个节点（分支或轮）：右侧正文与下一轮的落点都跟着它走。 */
  function focusNode(id: string): void {
    selected.value = id || TRUNK_ID;
  }

  /** 回到主干（切领域 / 换库时用）。 */
  function resetFocus(): void {
    selected.value = TRUNK_ID;
    sediment.value = null;
    warning.value = null;
  }

  /** 开一条支线并切进去（`parent` 为分支 id，null 即挂主干下）；返回新分支 id。 */
  async function openBranchAt(label: string, parent: string | null): Promise<string | null> {
    const domain = deps.domain();
    const text = label.trim();
    if (!domain || !text) return null;
    deps.onError(null);
    try {
      const id = await openBranch(deps.dbParam(), domain, text, parent);
      await loadSessionTree();
      focusNode(id);
      return id;
    } catch (e) {
      deps.onError(String(e));
      return null;
    }
  }

  /**
   * 折叠一条支线（写摘要并关闭），随后回到它的父分支。
   *
   * 摘要会进主干的状态摘要——这是支线唯一回流主干的东西。
   */
  async function foldBranch(id: string, summary: string): Promise<void> {
    const domain = deps.domain();
    const text = summary.trim();
    if (!domain || !text) return;
    const parent = branchParentId(sessionTree.value, id);
    deps.onError(null);
    try {
      await closeBranch(deps.dbParam(), domain, id, text);
      await loadSessionTree();
      focusNode(parent ?? TRUNK_ID);
    } catch (e) {
      deps.onError(String(e));
    }
  }

  /**
   * 就某个术语开一条支线并切进去（设计 5.7：chip 点击 → 侧栏 = 支线车道，主线不动）。
   *
   * 该术语若已有一条**活**支线，直接切过去而不是再开一条（免得点两次就两条）。
   * 「活」不只是"没折叠过"：折叠后又在里面说过话 / 下钻过的支线照样是活的
   * （见 `isBranchLive`）——折叠不是终态，它是"当时把结论回流了主干"。
   */
  async function askAboutTerm(term: string): Promise<void> {
    const existing = flattenBranches(sessionTree.value).find(
      (node) => node.id !== TRUNK_ID && isBranchLive(node) && node.label === term,
    );
    if (existing) {
      focusNode(existing.id);
      return;
    }
    await openBranchAt(term, activeBranch.value);
  }

  /**
   * 跑一轮：发消息 → 等回复 → 刷新会话树。
   *
   * 上下文由后端从状态库现取（设计 5.9：主干不靠聊天记录），所以这里**不传历史**。
   * 在支线里说话时带上 `branch`——那一轮不会回流主干。
   *
   * 发完**聚焦新出现的轮卡片**（ADR-0008 决策 5 的用处）：轮号由后端在
   * `ChatTurn.turn` 里带回来，不能靠「上一轮 + 1」推。
   */
  async function send(text: string): Promise<void> {
    const message = text.trim();
    const domain = deps.domain();
    if (!message || !domain || chatting.value) return;

    const branch = activeBranch.value;
    const branchKey = selectedBranch.value;
    chatting.value = true;
    deps.onError(null);
    sediment.value = null;
    warning.value = null;
    let turn: ChatTurn | null = null;
    try {
      turn = await chat(deps.dbParam(), domain, message, branch);
      sediment.value = {
        cards: turn.cards,
        pending: turn.pending,
        terms: turn.terms,
        rejections: turn.rejections,
      };
      warning.value = turn.session_warning;
    } catch (e) {
      deps.onError(String(e));
    } finally {
      // 无论成败都重新投影：失败的那一轮也已经落在事实源里（能看见它结束于什么）
      await deps.onSediment();
      await loadSessionTree();
      if (turn?.turn != null) {
        const id = `${branchKey}#t${turn.turn}`;
        if (flattenTurns(sessionTree.value).some((node) => node.id === id)) focusNode(id);
      }
      chatting.value = false;
    }
  }

  return {
    sessionTree,
    chatting,
    selected,
    sediment,
    warning,
    branchLabels,
    selectedBranch,
    activeBranch,
    activeBranchLabel,
    loadSessionTree,
    focusNode,
    resetFocus,
    openBranchAt,
    foldBranch,
    askAboutTerm,
    send,
  };
}
