/**
 * 主区视图（工作台中间那块显示什么）。
 *
 * 这是**纯数据**：视图清单放在这里，`AppSidebar` 照着渲染、`App` 照着切换，
 * 加一个视图不用去改两处 switch。
 *
 * 标签用**用户目标**，不用内部模块名：会话 → 学习、知识图谱 → 知识地图、
 * 费曼检查 → 讲回来、研究线 → 生成课程。收起侧栏时只显示图标，标签在悬停提示里。
 */

/** 主区视图 id。 */
export type CenterView = "conversation" | "graph" | "check" | "research";

/** 视图清单的一项。 */
export interface ViewSpec {
  id: CenterView;
  /** 侧栏上的字。 */
  label: string;
  /** 一句话说明（悬浮提示）。 */
  hint: string;
}

/** 按顺序列出主区视图。 */
export const VIEWS: ViewSpec[] = [
  {
    id: "conversation",
    label: "学习",
    hint: "主线按课程顺序推进；左边看会话树，右边读/接着聊",
  },
  {
    id: "graph",
    label: "知识地图",
    hint: "思维导图式课程地图；依赖边是可开关的叠加层",
  },
  {
    id: "check",
    label: "讲回来",
    hint: "用自己的话讲一遍，找出没懂的地方（费曼检查）",
  },
  {
    id: "research",
    label: "生成课程",
    hint: "给一个领域名，先生成课程结构（阶段进展实时可见）",
  },
];
