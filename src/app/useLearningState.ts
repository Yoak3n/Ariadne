/**
 * 学习状态入口 composable：只做装配与生命周期，状态与 IO 分离。
 *
 * 各功能的传输在 `shared/api/`，纯逻辑在 `features/<功能>/lib/`，渲染在 `features/<功能>/components/`，
 * 线②交流线（对话 + 会话树）在 `useChatLine.ts`——这里只把它装进来并把「当前领域」注入给它。
 *
 * 库只有一份（应用数据目录下的 `state.db`），路径由后端解析，前端不传。
 * 所有写操作走同一条收口：调 API → 刷新快照与回收站（不做乐观更新，
 * 免得前端状态和库里的真实状态各说各话）。
 */

import { ref, shallowRef } from "vue";

import {
  addPathEntry,
  deleteCourse as deleteCourseApi,
  fetchDomains,
  fetchSnapshot,
  fetchTrash,
  renameNode,
  reparentNode,
  moveNode as moveHumanOrder,
  moveNodeBefore as moveHumanOrderBefore,
  resolvePathEntry,
  restoreCard,
  restoreNode,
  retireCard,
  retireNode,
  setCardDoubt,
  setNodeLifecycle,
  updateCardOneLine,
} from "../shared/api/learning";
import { useChatLine } from "../features/conversation/composables/useChatLine";
import { useFeynmanCheck } from "../features/check/composables/useFeynmanCheck";
import type { CardAction, DomainRow, NodeAction, Snapshot, Trash } from "../shared/types";

/** 用户撤下时的默认理由（回收站可见，可恢复）。 */
const USER_RETIRE_REASON = "用户撤下";

/** 上次学习的领域（重启后优先回到它，而不是最新创建的那门）。 */
const LAST_DOMAIN_KEY = "ariadne.last-domain";

function readLastDomain(): string | null {
  try {
    return localStorage.getItem(LAST_DOMAIN_KEY);
  } catch {
    return null;
  }
}

function writeLastDomain(name: string): void {
  try {
    localStorage.setItem(LAST_DOMAIN_KEY, name);
  } catch {
    // 隐私模式 / 存储被禁：记不住不是错误，回落到 domains[0] 即可
  }
}

/** 删除课程后清掉「上次学习」，否则 reload 会拿着已删的 name 去找。 */
function clearLastDomain(): void {
  try {
    localStorage.removeItem(LAST_DOMAIN_KEY);
  } catch {
    // 清不掉也不阻塞删除
  }
}

export function useLearningState() {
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
  /** 课程删除中（对话框的忙碌态）。 */
  const deleting = ref(false);
  /** 首屏取数是否已经跑完（区分「还在读」与「确实没有课程」）。 */
  const booted = ref(false);
  /** 错误信息（含「库还不存在」这类可执行提示，也含写操作的拒绝理由）。 */
  const error = ref<string | null>(null);

  // 线②交流线：对话 + 会话树（自己不管领域与快照，靠下面注入的取值函数）
  const chatLine = useChatLine({
    domain: () => current.value,
    // 「这个术语问过没有」= 库里有没有一张 concept 等于它的活跃卡。
    // 快照就是全量，零 IPC；术语表那 15 字解释不算（它不是回答）。
    cardOfTerm: (term) => snapshot.value?.cards.find((c) => c.concept === term) ?? null,
    onSediment: () => refresh(),
    onError: (message) => {
      error.value = message;
    },
  });

  // 线③费曼检查：判定会改库（缺的块 → 待补、讲清了 → 生命周期），结束必刷快照
  const checkLine = useFeynmanCheck({
    domain: () => current.value,
    onSediment: () => refresh(),
    onError: (message) => {
      error.value = message;
    },
  });

  /** 首次进入：取领域与快照。 */
  async function init(): Promise<void> {
    await reload();
  }

  /** 空主线自动开讲的「已尝试」标记：每个领域只自动起一次（失败不循环，避免烧钱）。 */
  const autoOpened = ref<string | null>(null);

  /**
   * 空主线自动开讲：一进领域就是空盘时，把「当前这一节」自动讲起来——
   * 第一张卡先有内容，用户才知道在学什么、也才有地方点「分支」提问。
   * 没有当前位置（或图是空的）就不起，留给「开始学习 / 下一节」手动开。
   */
  async function maybeAutoOpen(): Promise<void> {
    const domain = current.value;
    const snap = snapshot.value;
    if (!domain || !snap || chatLine.chatting.value) return;
    if (autoOpened.value === domain) return;
    if (chatLine.hasTurns.value) {
      autoOpened.value = domain; // 已有内容，不再自动
      return;
    }
    const nodeId = snap.current_node_id;
    if (snap.nodes.length === 0 || !nodeId || !snap.nodes.some((n) => n.id === nodeId)) {
      return; // 没得开；以后有位置了再试
    }
    autoOpened.value = domain;
    await chatLine.startSection(nodeId);
  }

  /**
   * 重新载入领域列表与快照。
   *
   * `preferred` 用于生成完成后的交接（新领域刚建出来，必须显式选中）；
   * 否则回到上次学习的领域，最后才是最新创建的那门。
   *
   * `autoOpen = false` 给删除后的回退用：换到剩下那门课时不要自动开讲（别替用户烧一轮）。
   */
  async function reload(preferred?: string, autoOpen = true): Promise<void> {
    error.value = null;
    booted.value = false;
    chatLine.resetFocus();
    try {
      domains.value = await fetchDomains();
      const saved = readLastDomain();
      current.value =
        (preferred && domains.value.some((d) => d.name === preferred) ? preferred : null) ??
        domains.value.find((d) => d.name === saved)?.name ??
        domains.value[0]?.name ??
        null;
      await refresh();
      if (current.value) {
        writeLastDomain(current.value);
        if (autoOpen) void maybeAutoOpen();
      }
    } catch (e) {
      domains.value = [];
      snapshot.value = null;
      error.value = String(e);
    } finally {
      booted.value = true;
    }
  }

  /** 同时刷新快照、回收站与会话树。 */
  async function refresh(): Promise<void> {
    await loadSnapshot();
    await loadTrash();
    await chatLine.loadSessionTree();
  }

  /** 载入当前领域的快照；没有领域是正常空态，不当作错误。 */
  async function loadSnapshot(): Promise<void> {
    if (!current.value) {
      snapshot.value = null;
      loading.value = false;
      return;
    }
    loading.value = true;
    error.value = null;
    try {
      snapshot.value = await fetchSnapshot(current.value);
    } catch (e) {
      snapshot.value = null;
      error.value = String(e);
    } finally {
      loading.value = false;
    }
  }

  /** 载入回收站；没有领域时清空。 */
  async function loadTrash(): Promise<void> {
    if (!current.value) {
      trash.value = { nodes: [], cards: [] };
      return;
    }
    try {
      trash.value = await fetchTrash(current.value);
    } catch {
      trash.value = { nodes: [], cards: [] };
    }
  }

  /** 切换领域。 */
  async function select(name: string): Promise<void> {
    current.value = name;
    writeLastDomain(name);
    // 分支 id 是按领域的会话局部的，换领域必须丢掉当前支线
    chatLine.resetFocus();
    await refresh();
    void maybeAutoOpen();
  }

  /**
   * 删除一门课程（库行 + 应用私有文件；不可恢复）。
   *
   * 收 `DomainRow` 而不是 name：同名课程可能是两行，删除必须精确到行。
   * 删除后不自动开讲剩下那门课——换课的开讲是用户的动作，不该由删除代劳。
   */
  async function deleteCourse(domain: DomainRow): Promise<void> {
    if (chatLine.chatting.value || checkLine.running.value) {
      throw new Error("正在上课或检查，结束之后再删课程");
    }
    deleting.value = true;
    try {
      await deleteCourseApi(domain.id);
      if (readLastDomain() === domain.name) clearLastDomain();
      await reload(undefined, false);
    } finally {
      deleting.value = false;
    }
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
    const domain = current.value ?? undefined;
    await mutate(async () => {
      switch (a.kind) {
        case "learn":
          // 开始学习：后端先收束（本节有互动时）再在主线开讲该节
          await chatLine.startSection(a.nodeId);
          break;
        case "mark":
          // 「插入我想搞懂 X」= 记一条待补项，全景图保持冻结
          await addPathEntry(domain, "pending", a.nodeId, `我想搞懂：${a.label ?? ""}`);
          break;
        case "rename":
          if (a.label) await renameNode(a.nodeId, a.label);
          break;
        case "reparent":
          await reparentNode(a.nodeId, a.parentId ?? null);
          break;
        case "reorder":
          if (a.direction) await moveHumanOrder(a.nodeId, a.direction);
          break;
        case "reorder_before":
          await moveHumanOrderBefore(a.nodeId, a.beforeId ?? null);
          break;
        case "lifecycle":
          if (a.lifecycle) await setNodeLifecycle(a.nodeId, a.lifecycle);
          break;
        case "retire":
          await retireNode(a.nodeId, USER_RETIRE_REASON);
          break;
      }
    });
  }

  /** 卡片动作（设计 5.4 的处置权）。 */
  async function runCardAction(a: CardAction): Promise<void> {
    await mutate(async () => {
      switch (a.kind) {
        case "edit":
          if (a.oneLine !== undefined) await updateCardOneLine(a.cardId, a.oneLine);
          break;
        case "doubt":
          await setCardDoubt(a.cardId, a.doubt ?? false);
          break;
        case "retire":
          await retireCard(a.cardId, USER_RETIRE_REASON);
          break;
      }
    });
  }

  /** 从回收站恢复。 */
  async function restore(kind: "node" | "card", id: string): Promise<void> {
    await mutate(() => (kind === "node" ? restoreNode(id) : restoreCard(id)));
  }

  /** 标记一条待补项已解决。 */
  async function resolveEntry(entryId: string): Promise<void> {
    await mutate(() => resolvePathEntry(entryId));
  }

  /** 一键「我懂了」：把节点生命周期往前推一档（由调用方算好目标档位）。 */
  async function advanceLifecycle(nodeId: string, lifecycle: string): Promise<void> {
    await runNodeAction({ kind: "lifecycle", nodeId, lifecycle });
  }

  return {
    domains,
    current,
    snapshot,
    trash,
    loading,
    booted,
    error,
    deleting,
    init,
    reload,
    refresh,
    loadSnapshot,
    select,
    deleteCourse,
    runNodeAction,
    runCardAction,
    restore,
    resolveEntry,
    advanceLifecycle,
    // 线③费曼检查（判定 + 落点）
    checkRunning: checkLine.running,
    checkReport: checkLine.report,
    runCheck: checkLine.run,
    // 线②交流线（对话 + 会话树）整块透出
    ...chatLine,
  };
}
