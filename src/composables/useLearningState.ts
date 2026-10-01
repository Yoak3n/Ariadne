/**
 * 学习状态入口 composable：只做装配与生命周期，状态与 IO 分离。
 *
 * 传输在 `api/learning.ts`，纯逻辑在 `lib/tree.ts`，渲染在 `components/`。
 * 所有写操作走同一条收口：调 API → 刷新快照与回收站（不做乐观更新，
 * 免得前端状态和库里的真实状态各说各话）。
 */

import { computed, ref, shallowRef } from "vue";

import {
  addPathEntry,
  chat,
  fetchDbPath,
  fetchDomains,
  fetchSnapshot,
  fetchTrash,
  renameNode,
  reparentNode,
  resolvePathEntry,
  restoreCard,
  restoreNode,
  retireCard,
  retireNode,
  setCardDoubt,
  setNodeLifecycle,
  updateCardOneLine,
} from "../api/learning";
import type {
  CardAction,
  ChatMessage,
  DomainRow,
  NodeAction,
  Snapshot,
  Trash,
} from "../types";

/** 用户撤下时的默认理由（回收站可见，可恢复）。 */
const USER_RETIRE_REASON = "用户撤下";

export function useLearningState() {
  /** 应用默认库路径（应用数据目录，仅展示与兜底用）。 */
  const defaultDbPath = ref("");
  /** 用户显式指定的库路径（开发期指向 runs/ 下的库）。 */
  const dbOverride = ref("");
  /** 领域列表。 */
  const domains = shallowRef<DomainRow[]>([]);
  /** 当前选中的领域名。 */
  const current = ref<string | null>(null);
  /** 当前领域快照。 */
  const snapshot = shallowRef<Snapshot | null>(null);
  /** 回收站。 */
  const trash = shallowRef<Trash>({ nodes: [], cards: [] });
  /** 读取中。 */
  const loading = ref(false);
  /** 错误信息（含「库还不存在」这类可执行提示，也含写操作的拒绝理由）。 */
  const error = ref<string | null>(null);
  /** 主干对话消息（前端内存态；事实源是会话 JSONL）。 */
  const messages = ref<ChatMessage[]>([]);
  /** 主干一轮进行中（长耗时，UI 要禁用输入）。 */
  const chatting = ref(false);

  /** 实际生效的库路径（展示用）。 */
  const effectiveDb = computed(() => dbOverride.value.trim() || defaultDbPath.value);

  /** 传给 IPC 的库路径覆盖值；空串视同未指定。 */
  function overrideParam(): string | undefined {
    return dbOverride.value.trim() || undefined;
  }

  /** 首次进入：取默认路径 → 载入领域与快照。 */
  async function init(): Promise<void> {
    try {
      defaultDbPath.value = await fetchDbPath();
    } catch (e) {
      error.value = String(e);
      return;
    }
    await reload();
  }

  /** 重新载入领域列表与首个领域的快照。 */
  async function reload(): Promise<void> {
    error.value = null;
    try {
      domains.value = await fetchDomains(overrideParam());
      current.value = domains.value[0]?.name ?? null;
      await refresh();
    } catch (e) {
      domains.value = [];
      snapshot.value = null;
      error.value = String(e);
    }
  }

  /** 同时刷新快照与回收站。 */
  async function refresh(): Promise<void> {
    await loadSnapshot();
    await loadTrash();
  }

  /** 载入当前领域的快照。 */
  async function loadSnapshot(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      snapshot.value = await fetchSnapshot(overrideParam(), current.value ?? undefined);
    } catch (e) {
      snapshot.value = null;
      error.value = String(e);
    } finally {
      loading.value = false;
    }
  }

  /** 载入回收站。 */
  async function loadTrash(): Promise<void> {
    try {
      trash.value = await fetchTrash(overrideParam(), current.value ?? undefined);
    } catch {
      trash.value = { nodes: [], cards: [] };
    }
  }

  /** 切换领域。 */
  async function select(name: string): Promise<void> {
    current.value = name;
    await refresh();
  }

  /** 指定库路径并重新载入。 */
  async function useDb(path: string): Promise<void> {
    dbOverride.value = path;
    await reload();
  }

  /** 写操作统一收口：执行 → 刷新；失败把理由回显给用户。 */
  async function mutate(op: () => Promise<unknown>): Promise<void> {
    error.value = null;
    try {
      await op();
      await refresh();
    } catch (e) {
      error.value = String(e);
    }
  }

  /** 节点动作（设计 5.3 的四类 + 撤下）。 */
  async function runNodeAction(a: NodeAction): Promise<void> {
    const db = overrideParam();
    const domain = current.value ?? undefined;
    await mutate(async () => {
      switch (a.kind) {
        case "mark":
          // 「插入我想搞懂 X」= 记一条待补项，全景图保持冻结
          await addPathEntry(db, domain, "pending", a.nodeId, `我想搞懂：${a.label ?? ""}`);
          break;
        case "rename":
          if (a.label) await renameNode(db, a.nodeId, a.label);
          break;
        case "reparent":
          await reparentNode(db, a.nodeId, a.parentId ?? null);
          break;
        case "lifecycle":
          if (a.lifecycle) await setNodeLifecycle(db, a.nodeId, a.lifecycle);
          break;
        case "retire":
          await retireNode(db, a.nodeId, USER_RETIRE_REASON);
          break;
      }
    });
  }

  /** 卡片动作（设计 5.4 的处置权）。 */
  async function runCardAction(a: CardAction): Promise<void> {
    const db = overrideParam();
    await mutate(async () => {
      switch (a.kind) {
        case "edit":
          if (a.oneLine !== undefined) await updateCardOneLine(db, a.cardId, a.oneLine);
          break;
        case "doubt":
          await setCardDoubt(db, a.cardId, a.doubt ?? false);
          break;
        case "retire":
          await retireCard(db, a.cardId, USER_RETIRE_REASON);
          break;
      }
    });
  }

  /** 从回收站恢复。 */
  async function restore(kind: "node" | "card", id: string): Promise<void> {
    const db = overrideParam();
    await mutate(() => (kind === "node" ? restoreNode(db, id) : restoreCard(db, id)));
  }

  /** 标记一条待补项已解决。 */
  async function resolveEntry(entryId: string): Promise<void> {
    const db = overrideParam();
    await mutate(() => resolvePathEntry(db, entryId));
  }

  /** 一键「我懂了」：把节点生命周期往前推一档（由调用方算好目标档位）。 */
  async function advanceLifecycle(nodeId: string, lifecycle: string): Promise<void> {
    await runNodeAction({ kind: "lifecycle", nodeId, lifecycle });
  }

  /**
   * 主干一轮：发消息 → 等回复 → 刷新状态。
   *
   * 上下文由后端从状态库现取（设计 5.9：主干不靠聊天记录），所以这里**不传历史**。
   */
  async function send(text: string): Promise<void> {
    const message = text.trim();
    const domain = current.value;
    if (!message || !domain || chatting.value) return;

    messages.value.push({ role: "user", text: message });
    chatting.value = true;
    error.value = null;
    try {
      const turn = await chat(overrideParam(), domain, message);
      messages.value.push({
        role: "assistant",
        text: turn.reply,
        sediment: { cards: turn.cards, pending: turn.pending, rejections: turn.rejections },
        error: turn.error,
      });
      // 沉淀已经回库了，刷新一次让左栏跟上
      await refresh();
    } catch (e) {
      error.value = String(e);
      messages.value.push({ role: "assistant", text: "", error: String(e) });
    } finally {
      chatting.value = false;
    }
  }

  return {
    defaultDbPath,
    dbOverride,
    effectiveDb,
    domains,
    current,
    snapshot,
    trash,
    loading,
    error,
    messages,
    chatting,
    init,
    reload,
    refresh,
    loadSnapshot,
    select,
    useDb,
    runNodeAction,
    runCardAction,
    restore,
    resolveEntry,
    advanceLifecycle,
    send,
  };
}
