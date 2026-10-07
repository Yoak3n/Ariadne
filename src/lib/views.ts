/**
 * 主区视图（工作台中间那块显示什么）。
 *
 * 这是**纯数据**：视图清单放在这里，`AppHeader` 照着渲染、`App` 照着切换，
 * 加一个视图不用去改两处 switch。
 *
 * 视图切换**用文字标签，不用图标**：早先用「话 / 图 / 树 / 讲」四个单字当图标，
 * 不悬停猜不出是什么。四个视图名字都不长，直接写出来最省事。
 */

/** 主区视图 id。 */
export type CenterView = "chat" | "graph" | "tree" | "check";

/** 视图清单的一项。 */
export interface ViewSpec {
  id: CenterView;
  /** 顶栏上的字。 */
  label: string;
  /** 一句话说明（悬浮提示）。 */
  hint: string;
}

/** 按顺序列出主区视图。 */
export const VIEWS: ViewSpec[] = [
  {
    id: "chat",
    label: "对话",
    hint: "主干正文：一轮一块，支线折成摘要块（不与主干混排）",
  },
  {
    id: "graph",
    label: "知识图谱",
    hint: "思维导图式画布：树是默认呈现，依赖边是可开关的叠加层",
  },
  {
    id: "tree",
    label: "会话树",
    hint: "支线画布：谁挂在谁下面、在第几轮分岔",
  },
  {
    id: "check",
    label: "费曼检查",
    hint: "你讲回来，agent 对着图挑缺的：缺的落成待补，讲清了推到已检查",
  },
];
