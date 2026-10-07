/**
 * 线②交流线的状态与动作：对话消息 + 会话树（支线）。
 *
 * 只通过注入的取值函数拿「库路径 / 当前领域」，自己不管领域列表与快照——
 * 那是学习状态读侧（`useLearningState`）的事。
 *
 * 支线的意义（设计 5.9）：追问不污染主干。对话留在支线里，**折叠时写的一句话摘要**
 * 才回流主干视野。所以这里的动作就三件：切进切出、开一条、折叠一条。
 */

import { computed, ref, shallowRef } from "vue";

import {
  chat,
  closeBranch,
  fetchBranchTree,
  openBranch,
} from "../../../shared/api/learning";
import { branchParentId, flattenBranches, isBranchLive } from "../lib/branch";
import type { BranchNode, ChatMessage } from "../../../shared/types";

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

export function useChatLine(deps: ChatLineDeps) {
  /** 对话消息（前端内存态；事实源是会话 JSONL）。 */
  const messages = ref<ChatMessage[]>([]);
  /** 一轮进行中（长耗时，UI 要禁用输入）。 */
  const chatting = ref(false);
  /** 会话树（线②支线的投影；主干为根）。 */
  const branchTree = shallowRef<BranchNode | null>(null);
  /** 下一轮说在哪个分支（null = 主干）。 */
  const activeBranch = ref<string | null>(null);

  /** 分支 id → 标签（消息上标「这条是在哪条支线说的」）。 */
  const branchLabels = computed(() => {
    const map: Record<string, string> = {};
    for (const { node } of flattenBranches(branchTree.value)) {
      if (node.id) map[node.id] = node.label;
    }
    return map;
  });

  /** 当前所在位置的显示名（主干 / 支线标签）。 */
  const activeBranchLabel = computed(() => {
    const id = activeBranch.value;
    if (!id) return "主干";
    return branchLabels.value[id] ?? id;
  });

  /** 载入会话树；读不动就当作没有支线（不该拖垮整个面板）。 */
  async function loadBranchTree(): Promise<void> {
    const domain = deps.domain();
    if (!domain) {
      branchTree.value = null;
      return;
    }
    try {
      branchTree.value = await fetchBranchTree(deps.dbParam(), domain);
    } catch {
      branchTree.value = null;
    }
  }

  /**
   * 切到某条支线（`null` 回主干）。
   *
   * 纯前端游标：真正决定「这一轮写进哪儿」的是发送时带给后端的 `branch`。
   */
  function focusBranch(id: string | null): void {
    activeBranch.value = id;
  }

  /** 开一条支线并切进去（`parent` 为 null 即挂主干下）；返回新分支 id。 */
  async function openBranchAt(label: string, parent: string | null): Promise<string | null> {
    const domain = deps.domain();
    const text = label.trim();
    if (!domain || !text) return null;
    deps.onError(null);
    try {
      const id = await openBranch(deps.dbParam(), domain, text, parent);
      activeBranch.value = id;
      await loadBranchTree();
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
    const parent = branchParentId(branchTree.value, id);
    deps.onError(null);
    try {
      await closeBranch(deps.dbParam(), domain, id, text);
      activeBranch.value = parent;
      await loadBranchTree();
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
    const existing = flattenBranches(branchTree.value).find(
      (item) => isBranchLive(item.node) && item.node.label === term,
    );
    if (existing?.node.id) {
      focusBranch(existing.node.id);
      return;
    }
    await openBranchAt(term, activeBranch.value);
  }

  /**
   * 跑一轮：发消息 → 等回复 → 刷新状态。
   *
   * 上下文由后端从状态库现取（设计 5.9：主干不靠聊天记录），所以这里**不传历史**。
   * 在支线里说话时带上 `branch`——那一轮不会回流主干。
   */
  async function send(text: string): Promise<void> {
    const message = text.trim();
    const domain = deps.domain();
    if (!message || !domain || chatting.value) return;

    const branch = activeBranch.value;
    messages.value.push({ role: "user", text: message, branch });
    chatting.value = true;
    deps.onError(null);
    try {
      const turn = await chat(deps.dbParam(), domain, message, branch);
      messages.value.push({
        role: "assistant",
        text: turn.reply,
        branch: turn.branch,
        sediment: {
          cards: turn.cards,
          pending: turn.pending,
          terms: turn.terms,
          rejections: turn.rejections,
        },
        error: turn.error,
      });
      // 沉淀已经回库了，刷新一次让左栏与会话树跟上
      await deps.onSediment();
    } catch (e) {
      deps.onError(String(e));
      messages.value.push({ role: "assistant", text: "", branch, error: String(e) });
    } finally {
      chatting.value = false;
    }
  }

  return {
    messages,
    chatting,
    branchTree,
    activeBranch,
    branchLabels,
    activeBranchLabel,
    loadBranchTree,
    focusBranch,
    openBranchAt,
    foldBranch,
    askAboutTerm,
    send,
  };
}
