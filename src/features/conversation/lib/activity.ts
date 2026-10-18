/**
 * 生成中的过程活动：解析后端 `chat://activity` 的一行 JSON，并归并成右栏要显示的形状。
 *
 * 与 `lib/phase.ts` 同一套路：解析**容错不抛**（事件是旁路，一条坏了不该炸界面），
 * 归并是纯函数（思考追加、工具按 id 配对）。
 *
 * 它不是事实源：轮末这份内存拼接就退场，留下来的那份是会话投影里的步明细
 * （`branch.ts::stepBlocks` 的折叠行「N 步 · M 次工具」）。
 */

import type { LiveActivity, ToolRunState } from "../../../shared/types";

/** 后端发来的一条活动（Rust `run::activity::Activity` 的线形状）。 */
export type Activity =
  | { kind: "thinking"; text: string }
  | { kind: "tool_start"; id: string; name: string; arguments: string }
  | { kind: "tool_done"; id: string; ok: boolean };

/**
 * 思考只留**最近一段**（按字符，尾部保留）。
 *
 * 等待期要看的是「它正在想什么」，不是全文——全文在轮末投影的「思考」折叠行里。
 * 留全量只会让这块的重新排版每帧都更贵，而屏幕上也放不下。
 */
export const THINKING_CAP = 6000;

/** 空的活动态（开一轮时用）。 */
export function emptyActivity(): LiveActivity {
  return { thinking: "", tools: [] };
}

/** 解析一行 JSON；形状不对返回 null（不抛）。 */
export function parseActivity(line: string): Activity | null {
  let raw: unknown;
  try {
    raw = JSON.parse(line);
  } catch {
    return null;
  }
  if (typeof raw !== "object" || raw === null) return null;
  const item = raw as Record<string, unknown>;
  switch (item.kind) {
    case "thinking":
      return typeof item.text === "string" ? { kind: "thinking", text: item.text } : null;
    case "tool_start":
      return typeof item.id === "string" &&
        typeof item.name === "string" &&
        typeof item.arguments === "string"
        ? { kind: "tool_start", id: item.id, name: item.name, arguments: item.arguments }
        : null;
    case "tool_done":
      return typeof item.id === "string" && typeof item.ok === "boolean"
        ? { kind: "tool_done", id: item.id, ok: item.ok }
        : null;
    default:
      return null;
  }
}

/** 归并一条活动（纯函数：返回新对象，交给 ref 触发更新）。 */
export function reduceActivity(state: LiveActivity, item: Activity): LiveActivity {
  switch (item.kind) {
    case "thinking":
      return { ...state, thinking: tail(state.thinking + item.text, THINKING_CAP) };
    case "tool_start": {
      const tool: ToolRunState = {
        id: item.id,
        name: item.name,
        arguments: item.arguments,
        status: "running",
      };
      return { ...state, tools: [...state.tools, tool] };
    }
    case "tool_done":
      return {
        ...state,
        tools: state.tools.map((tool): ToolRunState =>
          tool.id === item.id ? { ...tool, status: item.ok ? "ok" : "fail" } : tool,
        ),
      };
  }
}

/** 只留末尾 `cap` 个字符（超了加一个省略号，提示前面还有）。 */
function tail(text: string, cap: number): string {
  if (text.length <= cap) return text;
  return `…${text.slice(text.length - cap)}`;
}
