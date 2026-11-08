/**
 * 首次使用的纯逻辑：把后端六个管线阶段折成用户看得懂的三个步骤。
 *
 * 六阶段只进「详情」；首次使用只需要知道「还在找资料 / 在搭结构 / 快好了」。
 */

import type { StageProgress } from "../../features/research/composables/useResearchRun";

/** 首次使用展示的三个步骤。 */
export interface OnboardingStage {
  id: "gather" | "structure" | "prepare";
  label: string;
  hint: string;
  status: "idle" | "running" | "done";
}

/** 六个管线阶段 → 三个用户步骤（同一步骤内任一阶段开始就算开始）。 */
const GROUPS: ReadonlyArray<{
  id: OnboardingStage["id"];
  stageIds: readonly string[];
  label: string;
  hint: string;
}> = [
  {
    id: "gather",
    stageIds: ["disambiguate", "plan", "investigate"],
    label: "查找可靠资料",
    hint: "先看看这个领域该从哪讲起",
  },
  {
    id: "structure",
    stageIds: ["build", "spec"],
    label: "搭建课程结构",
    hint: "把概念排成一条能学下去的主线",
  },
  {
    id: "prepare",
    stageIds: ["deliver"],
    label: "准备第一节",
    hint: "马上就能开始学",
  },
];

/** 输入框旁边的例子（点一下填入；都是学习需求，不是领域名）。 */
export const COURSE_EXAMPLES = [
  "我想在两周内上手 Python 异步编程",
  "帮我把线性代数补到能读懂机器学习",
  "我想拍好人像，先学构图和用光",
] as const;

/** 把六阶段状态折成三步。 */
export function groupStages(stages: StageProgress[]): OnboardingStage[] {
  return GROUPS.map((group) => {
    const members = stages.filter((stage) => group.stageIds.includes(stage.id));
    const allDone = members.length > 0 && members.every((stage) => stage.status === "done");
    const anyStarted = members.some((stage) => stage.status !== "idle");
    const status: OnboardingStage["status"] = allDone
      ? "done"
      : anyStarted
        ? "running"
        : "idle";
    return { id: group.id, label: group.label, hint: group.hint, status };
  });
}

/** 进度条百分比（进行中的一步算一半，避免长时间停在整数上）。 */
export function stagePercent(stages: OnboardingStage[]): number {
  const done = stages.filter((stage) => stage.status === "done").length;
  const running = stages.some((stage) => stage.status === "running");
  return Math.min(100, Math.round(((done + (running ? 0.5 : 0)) / stages.length) * 100));
}
