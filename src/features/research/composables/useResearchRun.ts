/**
 * 线① 研究线的运行状态：订阅 `research://event`，把阶段进展沉淀成可渲染的状态。
 *
 * 与线②③ 不同，这条线是**长任务 + 事件流**：`research_generate` 立即返回，
 * 阶段开始/结束与进展 note 逐行推过来（后端 `output::subscribe` 投影）。
 * 这里只做「什么时候能开跑、事件怎么归位、结束要刷新什么」——取数与渲染分离。
 */

import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { onMounted, onUnmounted, ref, shallowRef } from "vue";

import type { ReferenceInput } from "../lib/references";

/** 阶段进度（六阶段固定顺序，见后端 `run/stage.rs` 的 Stage）。 */
export interface StageProgress {
  id: string;
  label: string;
  status: "idle" | "running" | "done";
}

/** 一行进展（阶段 note）。 */
export interface ResearchNote {
  stage: string;
  message: string;
}

/** 与后端 `pipeline.rs` 的 Stage::ALL 同序（标签只是显示名）。 */
export const STAGE_SPECS: ReadonlyArray<{ id: string; label: string }> = [
  { id: "disambiguate", label: "消歧" },
  { id: "plan", label: "研究计划" },
  { id: "investigate", label: "检索执行" },
  { id: "build", label: "构建" },
  { id: "spec", label: "分章规格" },
  { id: "deliver", label: "交付" },
];

/** note 保留条数（进程可能很长，只留尾部给界面滚动）。 */
const MAX_NOTES = 120;

export interface ResearchRunDeps {
  /** 结束时刷新（图谱/规格都改了库，快照与领域要跟上）；`domain` 是本次发起的领域。 */
  onFinished: (result: { ok: boolean; domain: string }) => void | Promise<void>;
  /** 失败回显（交给上层统一收口）。 */
  onError: (message: string) => void;
}

export function useResearchRun(deps: ResearchRunDeps) {
  /** 是否正在跑（长任务，禁重复发起）。 */
  const running = ref(false);
  /** 是否已请求停止（等后端收束到 finished 事件）。 */
  const stopping = ref(false);
  /** 阶段进度表。 */
  const stages = ref<StageProgress[]>(
    STAGE_SPECS.map((spec) => ({ ...spec, status: "idle" })),
  );
  /** 进展（最近的在后）。 */
  const notes = shallowRef<ResearchNote[]>([]);
  /** 最近的失败信息。 */
  const lastError = ref<string | null>(null);
  /** 本次发起的领域名（完成事件只带 ok，不带领域）。 */
  const submittedDomain = ref("");

  let unlisten: UnlistenFn | null = null;

  function applyLine(line: string): void {
    let event: { event?: string; stage?: string; message?: string };
    try {
      event = JSON.parse(line) as typeof event;
    } catch {
      return; // 非 JSON 行不该出现；忽略而不是打断
    }
    if (event.event === "stage_start" || event.event === "stage_end") {
      const target = stages.value.find((s) => s.id === event.stage);
      if (target) target.status = event.event === "stage_start" ? "running" : "done";
      return;
    }
    if (event.event === "note" && event.message) {
      const next: ResearchNote[] = [
        ...notes.value,
        { stage: event.stage ?? "assemble", message: event.message },
      ];
      notes.value = next.length > MAX_NOTES ? next.slice(next.length - MAX_NOTES) : next;
    }
  }

  onMounted(async () => {
    unlisten = await listen<string>("research://event", (e) => applyLine(e.payload));
    await listen<{ ok: boolean; error?: string }>("research://finished", (e) => {
      running.value = false;
      stopping.value = false;
      if (e.payload.ok) {
        lastError.value = null;
      } else {
        lastError.value = e.payload.error ?? "生成失败";
        deps.onError(lastError.value);
      }
      void deps.onFinished({ ok: e.payload.ok, domain: submittedDomain.value });
    });
  });

  onUnmounted(() => {
    unlisten?.();
    unlisten = null;
  });

  /** 起一次生成（`resume` = 断点续跑；`references` = 用户主动传入的资料）。 */
  async function start(
    domain: string,
    resume: boolean,
    references: ReferenceInput[] = [],
    courseDir: string | null = null,
  ): Promise<void> {
    const trimmed = domain.trim();
    if (!trimmed || running.value) return;
    submittedDomain.value = trimmed;
    running.value = true;
    stopping.value = false;
    lastError.value = null;
    notes.value = [];
    stages.value = STAGE_SPECS.map((spec) => ({ ...spec, status: "idle" }));
    try {
      await invoke("research_generate", {
        domain: trimmed,
        resume,
        references,
        courseDir,
      });
    } catch (error) {
      running.value = false;
      lastError.value = String(error);
      deps.onError(String(error));
    }
  }

  /** 请求停止（在途工具会被打断；等 finished 事件落地）。 */
  async function stop(): Promise<void> {
    if (!running.value || stopping.value) return;
    stopping.value = true;
    try {
      await invoke("research_cancel");
    } catch (error) {
      stopping.value = false;
      deps.onError(String(error));
    }
  }

  return { running, stopping, stages, notes, lastError, start, stop };
}
