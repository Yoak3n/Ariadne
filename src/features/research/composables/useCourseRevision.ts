/**
 * 课程修订的运行状态：规划（长任务 + 事件流）/ 应用 / 重开。
 *
 * 与 `useResearchRun` 分开：修订有独立的终局事件 `revision://finished`，
 * 进度只收 `research://event` 里 `stage === "revise"` 的 note；两个 listener
 * 都在 `onUnmounted` 清理（`useResearchRun` 的 finished listener 没有存句柄，
 * 不要复制那个写法）。
 */

import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { onMounted, onUnmounted, ref, shallowRef } from "vue";

import {
  applyCourseRevision,
  planCourseRevision,
  restartCourse,
} from "../../../shared/api/learning";
import type {
  RestartReport,
  RevisionApplied,
  RevisionPlanResult,
} from "../../../shared/types";

/** 进度 note 只留尾部（长任务不撑爆界面）。 */
const MAX_NOTES = 40;

export function useCourseRevision() {
  const planning = ref(false);
  const applying = ref(false);
  const restarting = ref(false);
  /** 最近一次规划结果（预览用）。 */
  const plan = shallowRef<RevisionPlanResult | null>(null);
  const error = ref<string | null>(null);
  const notes = ref<string[]>([]);

  let unlistenEvent: UnlistenFn | null = null;
  let unlistenFinished: UnlistenFn | null = null;

  function applyLine(line: string): void {
    let event: { event?: string; stage?: string; message?: string };
    try {
      event = JSON.parse(line) as typeof event;
    } catch {
      return;
    }
    if (event.event !== "note" || event.stage !== "revise" || !event.message) return;
    const next = [...notes.value, event.message];
    notes.value = next.length > MAX_NOTES ? next.slice(next.length - MAX_NOTES) : next;
  }

  onMounted(async () => {
    unlistenEvent = await listen<string>("research://event", (event) => applyLine(event.payload));
    unlistenFinished = await listen<{
      ok: boolean;
      plan?: RevisionPlanResult;
      error?: string;
    }>("revision://finished", (event) => {
      planning.value = false;
      if (event.payload.ok && event.payload.plan) {
        plan.value = event.payload.plan;
        error.value = null;
      } else {
        error.value = event.payload.error ?? "修订规划失败";
      }
    });
  });

  onUnmounted(() => {
    unlistenEvent?.();
    unlistenFinished?.();
    unlistenEvent = null;
    unlistenFinished = null;
  });

  /** 起一次规划；结果由 `revision://finished` 落到 `plan`。 */
  async function planRevision(
    domainId: string,
    domain: string,
    requirement: string,
  ): Promise<void> {
    if (planning.value) return;
    planning.value = true;
    plan.value = null;
    error.value = null;
    notes.value = [];
    try {
      await planCourseRevision(domainId, domain, requirement);
    } catch (e) {
      planning.value = false;
      error.value = String(e);
    }
  }

  /** 应用当前方案；干跑不通过或没有方案时返回 null。 */
  async function applyPlan(domainId: string): Promise<RevisionApplied | null> {
    if (!plan.value || !plan.value.dry_run.ok || applying.value) return null;
    applying.value = true;
    error.value = null;
    try {
      return await applyCourseRevision(domainId, plan.value.proposal);
    } catch (e) {
      error.value = String(e);
      return null;
    } finally {
      applying.value = false;
    }
  }

  /** 重开课程；`startNode` 一般是应用结果里的 `start_node_id`。 */
  async function restart(
    domainId: string,
    domain: string,
    startNode: string | null,
  ): Promise<RestartReport | null> {
    if (restarting.value) return null;
    restarting.value = true;
    error.value = null;
    try {
      return await restartCourse(domainId, domain, startNode);
    } catch (e) {
      error.value = String(e);
      return null;
    } finally {
      restarting.value = false;
    }
  }

  /** 关对话框 / 重新打开时清掉上一份方案。 */
  function reset(): void {
    plan.value = null;
    error.value = null;
    notes.value = [];
  }

  return {
    planning,
    applying,
    restarting,
    plan,
    error,
    notes,
    planRevision,
    applyPlan,
    restart,
    reset,
  };
}
