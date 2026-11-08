/**
 * 图谱卡片的「展示状态」上下文（与节点数据分开）。
 *
 * 为什么单独拿出来：`flowNodes` 里的 `data` 必须是稳定的——平移、缩放、悬停、
 * 钉住都不该重建它。但「谁亮谁暗」「是不是参考点」「是不是紧凑档」又确实会变，
 * 于是它们放在这里，由卡片自己订阅，只有值真的变了的那几张卡会重绘。
 *
 * 放进 `data` 的代价是：任一处变化都会生成一批新的 `data` 对象，Vue 认为
 * 整张图的卡片都变了——实测 39 张卡片的图在悬停时掉到 29fps。
 */

import type { ComputedRef, InjectionKey, Ref } from "vue";

/** 卡片能读到的画布展示状态。 */
export interface GraphFocusContext {
  /** 当前焦点（悬停或钉住）；null = 没有焦点。 */
  focusId: ComputedRef<string | null>;
  /** 有焦点时要亮的节点集合；null = 没有焦点（全都亮）。 */
  litSet: ComputedRef<ReadonlySet<string> | null>;
  /** 钉住的参考点（持久焦点）；null = 没钉。 */
  pinnedId: Ref<string | null>;
  /** 低缩放档：卡片只画名字（LOD 由缩放档位决定，与单个节点的数据无关）。 */
  compact: ComputedRef<boolean>;
}

/** 由 `useGraphCanvas` 提供，`NodeCard` 注入；不在图谱里单独用卡片时取不到。 */
export const GRAPH_FOCUS: InjectionKey<GraphFocusContext> = Symbol("ariadne-graph-focus");
