/**
 * 线②交流线的状态与动作：会话树（分支 + 轮）+ 发一轮。
 *
 * 只通过注入的取值函数拿「当前领域」，自己不管领域列表与快照——
 * 那是学习状态读侧（`useLearningState`）的事。
 *
 * **对话正文不再放前端内存**（ADR-0008）：事实源是 `session.jsonl`，后端投影
 * （`learning_session_turns`）把每轮的用户消息、模型回复、结束状态一并给出来。
 * 所以重启应用正文还在——此前 `messages` 一刷新就丢。
 *
 * 支线的意义（设计 5.9）：追问不污染主干。折叠时写的一句话摘要才回流主干视野。
 */

import { computed, onUnmounted, ref, shallowRef } from "vue";
import { listen } from "@tauri-apps/api/event";

import {
  chat,
  closeBranch,
  fetchSessionTurns,
  openBranch,
  sectionNext,
  sectionStart,
} from "../../../shared/api/learning";
import { parsePhase, type SectionPhase } from "../lib/phase";
import {
  branchOfNode,
  branchParentId,
  branchToParam,
  flattenBranches,
  flattenTurns,
  TRUNK_ID,
} from "../lib/branch";
import type { ChatTurn, SectionTurn, SessionNode } from "../../../shared/types";

/** 交流线的外部依赖（都由 `useLearningState` 注入）。 */
export interface ChatLineDeps {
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
  /** 库级拒收触发的自动纠正轮数（0 = 没发生）。 */
  corrections: number;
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
  /** 最近一次切节的收束正文（展示用；下一次切节或发话时被覆盖）。 */
  const converge = ref<string | null>(null);
  /**
   * 正在生成的正文（`chat://delta` 增量拼起来）。
   *
   * 它是**等待期间的显示**，不是事实源：轮末清空，正文以投影为准——
   * 免得前端这份拼接和库里的那一轮各说各话。
   */
  const streaming = ref("");
  /**
   * 换节流程的实时阶段（收束到第几层 / 开始生成）。
   *
   * 与 `streaming` 同性质：等待期间的显示，轮末清空。收束是逐级提炼
   * （每一级一次 LLM 往返），没有它用户只看得出「卡住了」。
   */
  const phase = ref<SectionPhase | null>(null);

  /**
   * 增量的缓冲：**按帧刷进 `streaming`**，不是每个 token 刷一次。
   *
   * 正文块是整块重排 markdown 的，逐 token 触发就是 O(n²) 的排版；
   * 一帧一次既看不出断点，也不至于把主线程占满。
   */
  let pendingDelta = "";
  let flushHandle: number | null = null;

  function flushDelta(): void {
    flushHandle = null;
    if (!pendingDelta) return;
    streaming.value += pendingDelta;
    pendingDelta = "";
  }

  /** 清空等待期间的显示（开新一轮、或轮末真卡片接手时）。 */
  function resetLive(): void {
    pendingDelta = "";
    if (flushHandle !== null) {
      cancelAnimationFrame(flushHandle);
      flushHandle = null;
    }
    streaming.value = "";
    phase.value = null;
  }

  // **创建时就订阅**，不等 onMounted：空主线的自动开讲是挂载回调里发起的
  // （`useLearningState.maybeAutoOpen`），等挂载再订阅会漏掉最开始那几个增量。
  const deltaListener = listen<string>("chat://delta", (event) => {
    pendingDelta += event.payload;
    if (flushHandle === null) flushHandle = requestAnimationFrame(flushDelta);
  });
  const phaseListener = listen<string>("chat://phase", (event) => {
    const next = parsePhase(event.payload);
    if (next) phase.value = next;
  });
  onUnmounted(() => {
    void deltaListener.then((unlisten) => unlisten());
    void phaseListener.then((unlisten) => unlisten());
  });

  /** 会话树里是否已经有轮（空主线要自动开讲，见 `useLearningState.maybeAutoOpen`）。 */
  const hasTurns = computed(() => flattenTurns(sessionTree.value).length > 0);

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

  /** 载入会话树；读不动就当作没有会话（不该拖垮整个面板）。 */
  async function loadSessionTree(): Promise<void> {
    const domain = deps.domain();
    if (!domain) {
      sessionTree.value = null;
      return;
    }
    try {
      sessionTree.value = await fetchSessionTurns(domain);
    } catch {
      sessionTree.value = null;
    }
  }

  /** 选中画布上的一个节点（分支或轮）：右侧正文与下一轮的落点都跟着它走。 */
  function focusNode(id: string): void {
    selected.value = id || TRUNK_ID;
  }

  /** 回到主干（切领域时用）。 */
  function resetFocus(): void {
    selected.value = TRUNK_ID;
    sediment.value = null;
    warning.value = null;
  }

  /**
   * 开一条支线并切进去（`parent` 为分支 id，null 即挂主干下）；返回新分支 id。
   *
   * `forkSeq` 给出时从该点分叉（轮卡片的「分支」传该轮 `seqEnd`——以被分叉的
   * 那段对话为基）；缺省 = 当前位置末尾。
   *
   * **支线不命名**：标签一律空串，身份就是内容——卡片标题用第一句话
   * （前端 `lib/branch.ts::branchTitleOf`）；收束与摘要侧有同样的回退。
   */
  async function openBranchAt(
    parent: string | null,
    forkSeq?: number | null,
  ): Promise<string | null> {
    const domain = deps.domain();
    if (!domain) return null;
    deps.onError(null);
    try {
      const id = await openBranch(domain, "", parent, forkSeq ?? null);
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
      await closeBranch(domain, id, text);
      await loadSessionTree();
      focusNode(parent ?? TRUNK_ID);
    } catch (e) {
      deps.onError(String(e));
    }
  }

  /**
   * 在当前位置开一条支线去问（术语 chip 点击 / 图谱双击都走这里，设计 5.7 的
   * 「支线车道」——主线不动）。
   *
   * 支线不命名，也就没有「同名复用」这一层了：每次点击都是开一条新支线
   * （身份看内容；点错了折叠即可）。
   */
  async function openBranchHere(): Promise<void> {
    await openBranchAt(activeBranch.value);
  }

  /**
   * 聚焦刚出现的那一轮（轮号由后端带回，不能靠「上一轮 + 1」推，ADR-0008 决策 5）。
   */
  function focusLastTurn(chat: ChatTurn): void {
    if (chat.turn == null) return;
    const branchKey = chat.branch ?? TRUNK_ID;
    const id = `${branchKey}#t${chat.turn}`;
    if (flattenTurns(sessionTree.value).some((node) => node.id === id)) focusNode(id);
  }

  /**
   * 开始学习某一节 / 推进下一节（主线学习）：
   * 后端先收束（本节有互动时），再定位置、在主线开讲；返回收束正文。
   */
  async function runSection(command: () => Promise<SectionTurn>): Promise<void> {
    const domain = deps.domain();
    if (!domain || chatting.value) return;
    chatting.value = true;
    resetLive();
    deps.onError(null);
    sediment.value = null;
    warning.value = null;
    try {
      const turn = await command();
      converge.value = turn.converge;
      await deps.onSediment();
      await loadSessionTree();
      focusLastTurn(turn.chat);
    } catch (e) {
      deps.onError(String(e));
    } finally {
      // 增量只是等待期间的显示：真卡片已经进了投影，这份拼接就该退场
      resetLive();
      chatting.value = false;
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

    // 主线不开放用户自定义消息：要问要答先在某轮点「分支」开一条支线
    const branch = activeBranch.value;
    if (branch === null) {
      deps.onError("主线不开放输入——请在某轮点「分支」再问");
      return;
    }
    chatting.value = true;
    resetLive();
    deps.onError(null);
    sediment.value = null;
    warning.value = null;
    let turn: ChatTurn | null = null;
    try {
      turn = await chat(domain, message, branch);
      sediment.value = {
        cards: turn.cards,
        pending: turn.pending,
        terms: turn.terms,
        rejections: turn.rejections,
        corrections: turn.corrections,
      };
      warning.value = turn.session_warning;
    } catch (e) {
      deps.onError(String(e));
    } finally {
      // 无论成败都重新投影：失败的那一轮也已经落在事实源里（能看见它结束于什么）
      await deps.onSediment();
      await loadSessionTree();
      if (turn) focusLastTurn(turn);
      resetLive();
      chatting.value = false;
    }
  }

  return {
    sessionTree,
    hasTurns,
    chatting,
    streaming,
    selected,
    sediment,
    warning,
    converge,
    phase,
    selectedBranch,
    activeBranch,
    loadSessionTree,
    focusNode,
    resetFocus,
    openBranchAt,
    foldBranch,
    openBranchHere,
    startSection,
    nextSection,
    send,
  };
}
