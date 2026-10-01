/**
 * 学习状态入口 composable：只做装配与生命周期，状态与 IO 分离。
 *
 * 传输在 `api/learning.ts`，纯逻辑在 `lib/tree.ts`，渲染在 `components/`。
 */

import { computed, ref, shallowRef } from "vue";

import { fetchDbPath, fetchDomains, fetchSnapshot, addPathEntry, resolvePathEntry } from "../api/learning";
import type { DomainRow, Snapshot } from "../types";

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
  /** 读取中。 */
  const loading = ref(false);
  /** 错误信息（含「库还不存在」这类可执行提示）。 */
  const error = ref<string | null>(null);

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
      await loadSnapshot();
    } catch (e) {
      domains.value = [];
      snapshot.value = null;
      error.value = String(e);
    }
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

  /** 切换领域。 */
  async function select(name: string): Promise<void> {
    current.value = name;
    await loadSnapshot();
  }

  /** 指定库路径并重新载入。 */
  async function useDb(path: string): Promise<void> {
    dbOverride.value = path;
    await reload();
  }

  /** 把某个节点标为待补（运行期写入 path_entry）。 */
  async function markPending(nodeId: string, label: string): Promise<void> {
    try {
      await addPathEntry(
        overrideParam(),
        current.value ?? undefined,
        "pending",
        nodeId,
        `待补：${label}`,
      );
      await loadSnapshot();
    } catch (e) {
      error.value = String(e);
    }
  }

  /** 标记一条路径记录已解决。 */
  async function resolveEntry(entryId: string): Promise<void> {
    try {
      await resolvePathEntry(overrideParam(), entryId);
      await loadSnapshot();
    } catch (e) {
      error.value = String(e);
    }
  }

  return {
    defaultDbPath,
    dbOverride,
    effectiveDb,
    domains,
    current,
    snapshot,
    loading,
    error,
    init,
    reload,
    loadSnapshot,
    select,
    useDb,
    markPending,
    resolveEntry,
  };
}
