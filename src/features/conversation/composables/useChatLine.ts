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
  approve as approveCommand,
  askTerm as askTermApi,
  chat,
  closeBranch,
  fetchSessionTurns,
  openBranch,
} from "../../../shared/api/learning";
import { emptyActivity, parseActivity, reduceActivity, type Activity } from "../lib/activity";
import { parsePhase, type SectionPhase } from "../lib/phase";
import type { Sediment } from "../lib/sediment";
import { useSectionActions } from "./useSectionActions";
import {
  branchOfNode,
  branchParentId,
  branchToParam,
  flattenBranches,
  flattenTurns,
  TRUNK_ID,
} from "../lib/branch";
import type {
  ApprovalPrompt,
  CardRow,
  ChatTurn,
  LiveActivity,
  SessionNode,
} from "../../../shared/types";

/** 交流线的外部依赖（都由 `useLearningState` 注入）。 */
export interface ChatLineDeps {
  /** 当前领域名。 */
  domain: () => string | null;
  /**
   * 按术语名找它**已经落下的卡**（`null` = 这个术语还没问过）。
   *
   * 这就是「问过没有」的判据：库里有一张 `concept` 等于术语名的活跃卡
   * （术语表那 15 字解释不算——它不是回答）。由 `useLearningState` 从快照里查，
   * 零 IPC。
   */
  cardOfTerm: (term: string) => CardRow | null;
  /** 一轮落库后刷新学习状态（沉淀回写快照，资料抽屉跟着更新）。 */
  onSediment: () => Promise<void>;
  /** 回显/清除错误（`null` = 清除）。 */
  onError: (message: string | null) => void;
}

/** 最近一轮的沉淀计数（投影里没有这层信息，只能由本轮返回的 ChatTurn 带出）。 */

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
   * 正在生成的过程活动（`chat://activity`：思考增量 + 工具往返）。
   *
   * 与 `streaming` 同性质：等待期显示，轮末清空。**它填的就是等待期那段静默**
   * ——实测换节首轮的前 100 秒只有思考与工具调用、没有正文，那段时间能看的只有它。
   */
  const activity = ref<LiveActivity>(emptyActivity());
  /**
   * 换节流程的实时阶段（收束到第几层 / 开始生成）。
   *
   * 与 `streaming` 同性质：等待期间的显示，轮末清空。收束是逐级提炼
   * （每一级一次 LLM 往返），没有它用户只看得出「卡住了」。
   */
  const phase = ref<SectionPhase | null>(null);
  /**
   * 等待用户确认的危险命令（`chat://approval`；桌面弹窗读它）。
   *
   * 只保留最新一条：一次 turn 里同一时刻只会有一条命令在等。
   */
  const pendingApproval = ref<ApprovalPrompt | null>(null);
  /**
   * 正在跑的那一轮落在哪条支线（null = 主干），以及**你问的那句**。
   *
   * 与 `streaming` 同性质：等待期间的显示，轮末清空。新卡片的占位要靠它落在
   * 对的支线上；右栏也要立刻把这一轮（你问的 + 正在到达的）当成当前的一轮来读——
   * 否则流式正文会接在上一轮后面，看着像"输出落在旧卡上"。
   */
  const pendingBranch = ref<string | null>(null);
  const pendingUser = ref<string | null>(null);
  /**
   * 生成期间是否正在回顾别的卡片（false = 右栏跟着正在跑的那一轮）。
   *
   * 生成默认把阅读位置放在实时输出上，但用户点开别的卡片时不能拦着他：
   * 这时右栏改读那张卡，生成在后台继续（`followLive` 可以回到实时输出）。
   * 新一轮开始与轮末复位。
   */
  const reviewing = ref(false);
  /**
   * 正在**原地重试**的那张主干轮卡 id（null = 没有）。
   *
   * 「重试本节」续跑的是失败的那一轮：画布据此把那张卡就地显示成生成中，
   * 不再在它后面多放一张占位卡。
   */
  const retryingTurn = ref<string | null>(null);

  /**
   * 刚点过的那个术语的卡（「秒开」看的就是它）。
   *
   * 由 `askTerm` 设置：卡的内容是 `write_card` 落下的原文，完整回答在那条支线的轮里
   * （点术语时一并聚焦过去）。**不随选中变化清掉**——右栏只在「还看着它的地盘」时
   * 显示（见 `ConversationCanvas` 的 `shownCard`），换到别处阅读它自己让位，回来又有。
   */
  const termCard = ref<CardRow | null>(null);

  /**
   * 实时增量（正文 + 活动）的缓冲：**按帧刷**，不是每个 token 刷一次。
   *
   * 正文块是整块重排 markdown 的，逐 token 触发就是 O(n²) 的排版；
   * 一帧一次既看不出断点，也不至于把主线程占满。活动走同一帧。
   */
  let pendingDelta = "";
  let pendingActivity: Activity[] = [];
  let flushHandle: number | null = null;

  function flushLive(): void {
    flushHandle = null;
    if (pendingDelta) {
      streaming.value += pendingDelta;
      pendingDelta = "";
    }
    if (pendingActivity.length) {
      let next = activity.value;
      for (const item of pendingActivity) next = reduceActivity(next, item);
      activity.value = next;
      pendingActivity = [];
    }
  }

  /** 清空等待期间的显示（开新一轮、或轮末真卡片接手时）。 */
  function resetLive(): void {
    pendingDelta = "";
    pendingActivity = [];
    if (flushHandle !== null) {
      cancelAnimationFrame(flushHandle);
      flushHandle = null;
    }
    streaming.value = "";
    activity.value = emptyActivity();
    phase.value = null;
    pendingApproval.value = null;
    pendingBranch.value = null;
    pendingUser.value = null;
  }

  // **创建时就订阅**，不等 onMounted：空主线的自动开讲是挂载回调里发起的
  // （`useLearningState.maybeAutoOpen`），等挂载再订阅会漏掉最开始那几个增量。
  const deltaListener = listen<string>("chat://delta", (event) => {
    pendingDelta += event.payload;
    if (flushHandle === null) flushHandle = requestAnimationFrame(flushLive);
  });
  const activityListener = listen<string>("chat://activity", (event) => {
    const item = parseActivity(event.payload);
    if (!item) return;
    pendingActivity.push(item);
    if (flushHandle === null) flushHandle = requestAnimationFrame(flushLive);
  });
  const phaseListener = listen<string>("chat://phase", (event) => {
    const next = parsePhase(event.payload);
    if (next) phase.value = next;
  });
  const approvalListener = listen<ApprovalPrompt>("chat://approval", (event) => {
    pendingApproval.value = event.payload;
  });
  onUnmounted(() => {
    void deltaListener.then((unlisten) => unlisten());
    void activityListener.then((unlisten) => unlisten());
    void phaseListener.then((unlisten) => unlisten());
    void approvalListener.then((unlisten) => unlisten());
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

  /**
   * 选中画布上的一个节点（分支或轮）：右侧正文与下一轮的落点都跟着它走。
   *
   * `byUser` 区分「用户点了卡片」与「代码挪选中」：只有前者会在生成期间把阅读
   * 位置从正在跑的那一轮切走（见 [`reviewing`]）。
   */
  function focusNode(id: string, byUser = false): void {
    if (byUser && chatting.value) reviewing.value = true;
    selected.value = id || TRUNK_ID;
  }

  /** 生成中回到实时输出：右栏重新跟着正在跑的那一轮。 */
  function followLive(): void {
    if (!chatting.value) return;
    reviewing.value = false;
    selected.value = pendingBranch.value ?? TRUNK_ID;
  }

  /** 回到主干（切领域时用）。 */
  function resetFocus(): void {
    selected.value = TRUNK_ID;
    reviewing.value = false;
    sediment.value = null;
    warning.value = null;
    termCard.value = null;
  }

  /** 一轮返回后的读数：沉淀计数 + 会话降级说明（`send` / `askTerm` 共用）。 */
  function absorb(turn: ChatTurn): void {
    sediment.value = {
      cards: turn.cards,
      pending: turn.pending,
      terms: turn.terms,
      rejections: turn.rejections,
      corrections: turn.corrections,
    };
    warning.value = turn.session_warning;
  }

  /**
   * 开一条支线并切进去（`parent` 为分支 id，null 即挂主干下）；返回新分支 id。
   *
   * `forkSeq` 给出时从该点分叉（轮卡片的「分支」传该轮 `seqEnd`——以被分叉的
   * 那段对话为基）；缺省 = 当前位置末尾。
   *
   * **支线不命名**：标签一律空串，身份就是内容——要看它谈了什么，点它的轮卡。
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
      // 生成中点「新开支线」也是主动翻看：别让实时输出把阅读位置抢回去
      if (chatting.value) reviewing.value = true;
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
   * 点术语：**问过就直接看，没问过就替他问**（线②的追问入口，设计 5.7）。
   *
   * - 有卡（判据见 [`ChatLineDeps.cardOfTerm`]）：不开新支线——把选中挪到那张卡落下的
   *   支线（右栏立刻就是那轮的完整回答），并把卡面交给右栏显示；卡没有支线
   *   （生成线 / 主干落的）就只显示卡面。
   * - 没卡：先开一条支线，再**自动发一条术语追问**——问题与「讲完落一张卡」的要求
   *   都在后端组装，用户不用打字；这一轮落下的卡就是该术语的卡，下次点它走上一支。
   *
   * 先开再问是**顺序要求**：等待期的占位卡按「这一轮落在哪条支线」定位，支线得先在树里。
   */
  async function askTerm(term: string): Promise<void> {
    const name = term.trim();
    const domain = deps.domain();
    if (!name || !domain || chatting.value) return;

    const card = deps.cardOfTerm(name);
    if (card) {
      // 卡不一定指得到支线：生成线 / 主干落的卡没有支线，日志被清过的老卡还可能指空——
      // 指得到就把那轮的完整回答调出来（零 LLM），指不到就只显示卡面
      const branch = card.creator_branch;
      if (branch && flattenBranches(sessionTree.value).some((node) => node.id === branch)) {
        focusNode(branch);
      }
      termCard.value = card;
      return;
    }

    const branch = await openBranchAt(activeBranch.value);
    if (!branch) return;
    reviewing.value = false;
    chatting.value = true;
    resetLive();
    deps.onError(null);
    sediment.value = null;
    warning.value = null;
    termCard.value = null;
    pendingBranch.value = branch;
    let turn: ChatTurn | null = null;
    try {
      turn = await askTermApi(domain, name, branch);
      absorb(turn);
    } catch (e) {
      deps.onError(String(e));
    } finally {
      // 与 send() 同一条收尾：无论成败都重投影（失败的那一轮也落在事实源里）
      await deps.onSediment();
      await loadSessionTree();
      // 用户在等待期翻到别的卡片时，别把选中抢回新落下的这一轮
      if (turn && !reviewing.value) focusLastTurn(turn);
      // 这一轮落下的卡（写了才有）就是术语的卡：现在就把它显示出来
      termCard.value = deps.cardOfTerm(name);
      resetLive();
      reviewing.value = false;
      chatting.value = false;
    }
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

  /** 最近一条主干轮的卡 id（原地重试用；树里还没有就 null）。 */
  function lastTrunkTurnId(): string | null {
    let last: string | null = null;
    for (const node of flattenTurns(sessionTree.value)) {
      if (node.branch === TRUNK_ID && node.turn != null) last = node.id;
    }
    return last;
  }

  // 主线课程推进（开始 / 下一节 / 重试本节）在独立 composable 里；这里只接线。
  const { startSection, nextSection, retrySection } = useSectionActions({
    domain: deps.domain,
    chatting,
    reviewing,
    retryingTurn,
    lastTrunkTurnId,
    converge,
    sediment,
    warning,
    resetLive,
    loadSessionTree,
    focusLastTurn,
    onError: deps.onError,
    onSediment: deps.onSediment,
  });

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
    reviewing.value = false;
    chatting.value = true;
    resetLive();
    deps.onError(null);
    sediment.value = null;
    warning.value = null;
    // 新卡片从发出去那一刻就存在：占位落在这一条支线上，右栏读的就是这一轮
    pendingBranch.value = branch;
    pendingUser.value = message;
    let turn: ChatTurn | null = null;
    try {
      turn = await chat(domain, message, branch);
      absorb(turn);
    } catch (e) {
      deps.onError(String(e));
    } finally {
      // 无论成败都重新投影：失败的那一轮也已经落在事实源里（能看见它结束于什么）
      await deps.onSediment();
      await loadSessionTree();
      // 用户在等待期翻到别的卡片时，别把选中抢回新落下的这一轮
      if (turn && !reviewing.value) focusLastTurn(turn);
      resetLive();
      reviewing.value = false;
      chatting.value = false;
    }
  }

  /** 弹窗决议：先清提示，再把决议回给正在等待的工具调用。 */
  async function resolveApproval(allow: boolean): Promise<void> {
    const prompt = pendingApproval.value;
    if (!prompt) return;
    pendingApproval.value = null;
    try {
      await approveCommand(prompt.call_id, allow);
    } catch (error) {
      warning.value = `审批回执失败：${String(error)}`;
    }
  }

  return {
    sessionTree,
    hasTurns,
    chatting,
    streaming,
    activity,
    pendingApproval,
    resolveApproval,
    pendingBranch,
    pendingUser,
    reviewing,
    retryingTurn,
    selected,
    sediment,
    warning,
    converge,
    phase,
    termCard,
    selectedBranch,
    activeBranch,
    loadSessionTree,
    focusNode,
    followLive,
    resetFocus,
    openBranchAt,
    foldBranch,
    askTerm,
    startSection,
    nextSection,
    retrySection,
    send,
  };
}
