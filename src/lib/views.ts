/**
 * 主区视图（工作台中间那块显示什么）。
 *
 * 这是**纯数据**：视图清单放在这里，`Ribbon` 照着渲染、`App` 照着切换，
 * 加一个视图不用去改两处 switch。
 */

/** 主区视图 id。 */
export type CenterView = "chat" | "graph" | "tree" | "check";

/** 视图清单的一项。 */
export interface ViewSpec {
  id: CenterView;
  /** 导航条上的字（图标位）。 */
  glyph: string;
  label: string;
  /** 一句话说明（悬浮提示）。 */
  hint: string;
}

/** 按顺序列出主区视图。 */
export const VIEWS: ViewSpec[] = [
  {
    id: "chat",
    glyph: "话",
    label: "对话",
    hint: "主干正文：一轮一块，支线折成摘要块（不与主干混排）",
  },
  {
    id: "graph",
    glyph: "图",
    label: "知识图谱",
    hint: "思维导图式画布：树是默认呈现，依赖边是可开关的叠加层",
  },
  {
    id: "tree",
    glyph: "树",
    label: "会话树",
    hint: "支线画布：谁挂在谁下面、在第几轮分岔",
  },
  {
    id: "check",
    glyph: "讲",
    label: "费曼检查",
    hint: "你讲回来，agent 对着图挑缺的：缺的落成待补，讲清了推到已检查",
  },
];
