/**
 * 换节流程的实时阶段（`chat://phase` 载荷的前端镜像；Rust 侧 `run::stream::SectionPhase`）。
 *
 * 收束是**从叶往干逐级**做的：第 1 层最深，最后一层是主干；收束做完才是生成。
 * 纯逻辑放这里——解析与措辞都不碰 Vue，画布卡片的状态行与右栏进度条共用同一份说法
 * （同一件事只有一个说法，免得两处各写一句）。
 */

/** 一次换节的当前阶段。 */
export type SectionPhase =
  | {
      stage: "converge";
      /** 第几层（1 起；1 = 最深的那一层）。 */
      level: number;
      /** 共几层（收束点数 + 干级）。 */
      total: number;
      /** 这一层的名字（支线标签；干级是「主干」）。 */
      label: string;
      /** 是不是干级（最后一级）。 */
      trunk: boolean;
    }
  | { stage: "generate" };

/** 收束中的那一支（进度条只认它；`generate` 阶段没有层号）。 */
export type ConvergePhase = Extract<SectionPhase, { stage: "converge" }>;

/** 解析一行阶段 JSON；不是这一路的事件就返回 null（不猜、不抛）。 */
export function parsePhase(line: string): SectionPhase | null {
  let raw: unknown;
  try {
    raw = JSON.parse(line);
  } catch {
    return null;
  }
  const value = raw as {
    stage?: unknown;
    level?: unknown;
    total?: unknown;
    label?: unknown;
    trunk?: unknown;
  };
  if (value.stage === "generate") return { stage: "generate" };
  if (value.stage !== "converge") return null;
  if (typeof value.level !== "number" || typeof value.total !== "number") return null;
  return {
    stage: "converge",
    level: value.level,
    total: value.total,
    label: typeof value.label === "string" ? value.label : "",
    trunk: value.trunk === true,
  };
}

/** 一句话说清现在在干什么（卡片状态行与进度条标题共用）。 */
export function phaseText(phase: SectionPhase | null): string {
  if (!phase) return "正在准备本节";
  if (phase.stage === "generate") return "正在生成";
  return `收束摘要 · 第 ${phase.level}/${phase.total} 层`;
}

/** 这一层在收什么（干级与支线分开说）。 */
export function phaseTarget(phase: ConvergePhase): string {
  return phase.trunk ? "主干（最后一级）" : `支线「${phase.label}」`;
}
