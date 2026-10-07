/**
 * 学习状态入口 composable：只做装配与生命周期，状态与 IO 分离。
 *
 * 各功能的传输在 `shared/api/`，纯逻辑在 `features/<功能>/lib/`，渲染在 `features/<功能>/components/`，
 * 线②交流线（对话 + 会话树）在 `useChatLine.ts`——这里只把它装进来并把
 * 「库路径 / 当前领域」注入给它。
 *
 * 所有写操作走同一条收口：调 API → 刷新快照与回收站（不做乐观更新，
 * 免得前端状态和库里的真实状态各说各话）。
 */

import { computed, ref, shallowRef } from "vue";

import {
  addPathEntry,
  fetchDbPath,
  fetchDomains,
  fetchSavedDbPath,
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
  saveDbPath,
  setCardDoubt,
  setNodeLifecycle,
  updateCardOneLine,
} from "../shared/api/learning";
import { useAgentProfiles } from "../features/state/composables/useAgentProfiles";
import { useCalibration } from "../features/state/composables/useCalibration";
import { useChatLine } from "../features/conversation/composables/useChatLine";
import { useFeynmanCheck } from "../features/check/composables/useFeynmanCheck";
import type { CardAction, DomainRow, NodeAction, Snapshot, Trash } from "../shared/types";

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

  /** 实际生效的库路径（展示用）。 */
  const effectiveDb = computed(() => dbOverride.value.trim() || defaultDbPath.value);

  /** 传给 IPC 的库路径覆盖值；空串视同未指定。 */
  function overrideParam(): string | undefined {
    return dbOverride.value.trim() || undefined;
  }

  // 线②交流线：对话 + 会话树（自己不管领域与快照，靠下面注入的取值函数）
  const chatLine = useChatLine({
    dbParam: overrideParam,
    domain: () => current.value,
    onSediment: () => refresh(),
    onError: (message) => {
      error.value = message;
    },
  });

  // 线③费曼检查：判定会改库（缺的块 → 待补、讲清了 → 生命周期），结束必刷快照
  const checkLine = useFeynmanCheck({
    dbParam: overrideParam,
    domain: () => current.value,
    onSediment: () => refresh(),
    onError: (message) => {
      error.value = message;
    },
  });

  // 校准三参数（线①的真实输入）：读 + 回填；回填后刷快照保持一致
  const calibration = useCalibration({
    dbParam: overrideParam,
    domain: () => current.value,
    onSaved: () => refresh(),
    onError: (message) => {
      error.value = message;
    },
  });

  // 能力层画像目录（静态名单，读一次就够；与领域快照无关）
  const agentCatalog = useAgentProfiles({
    onError: (message) => {
      error.value = message;
    },
  });

  /** 首次进入：取默认路径与上次用过的路径 → 载入领域与快照。 */
  async function init(): Promise<void> {
    // 画像目录不依赖库与领域，跟首屏取数并行发，不占首屏关键路径
    void agentCatalog.load();
    try {
      defaultDbPath.value = await fetchDbPath();
      // 粘性路径必须在首次 reload 之前就位，否则首屏会白读一次默认库
      dbOverride.value = (await fetchSavedDbPath()) ?? "";
    } catch (e) {
      error.value = String(e);
      return;
    }
    await reload();
  }

  /** 重新载入领域列表与首个领域的快照。 */
  async function reload(): Promise<void> {
    error.value = null;
    chatLine.focusBranch(null);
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

  /** 同时刷新快照、回收站与会话树。 */
  async function refresh(): Promise<void> {
    await loadSnapshot();
    await loadTrash();
    await chatLine.loadBranchTree();
    await calibration.load();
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
    // 分支 id 是按领域的会话局部的，换领域必须丢掉当前支线
    chatLine.focusBranch(null);
    await refresh();
  }

  /** 指定库路径并重新载入；随后记住它，下次启动直接用它。 */
  async function useDb(path: string): Promise<void> {
    dbOverride.value = path;
    await reload();
    await rememberDbPath(path);
  }

  /** 记住库路径；记不住不该打断已经载入的库，所以只回显不抛。 */
  async function rememberDbPath(path: string): Promise<void> {
    try {
      await saveDbPath(path);
    } catch (e) {
      if (!error.value) error.value = `库路径没能记住：${e}`;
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
        case "reorder":
          if (a.direction) await moveHumanOrder(db, a.nodeId, a.direction);
          break;
        case "reorder_before":
          await moveHumanOrderBefore(db, a.nodeId, a.beforeId ?? null);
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
    // 校准三参数（读 + 回填）
    calibration: calibration.view,
    calibrationSaving: calibration.saving,
    saveCalibration: calibration.save,
    // 线③费曼检查（判定 + 落点）
    checkRunning: checkLine.running,
    checkReport: checkLine.report,
    runCheck: checkLine.run,
    // 能力层画像目录（有哪些现成 agent）
    agentProfiles: agentCatalog.profiles,
    agentsLoading: agentCatalog.loading,
    // 线②交流线（对话 + 会话树）整块透出
    ...chatLine,
  };
}
