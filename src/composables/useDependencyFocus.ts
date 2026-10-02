/**
 * 依赖叠加层的焦点状态（图谱画布的"一次只讲一个概念"那一半）。
 *
 * 从 `useGraphCanvas.ts` 里拆出来的：那边已经 341 行，而"看谁的依赖"与"画布几何"
 * 是两件独立的事——前者回答「先学谁」，后者回答「卡片摆哪儿」。
 *
 * 为什么依赖边不做"全画"选项（实测结论，别改回去）：39 个概念就有 39 条**跨分支**的
 * 依赖边（变量→控制流、函数→GIL、文件 I/O→日志…），画在树形布局上必然横穿整张图；
 * 开「全部」实测 77 条线糊成一片，用户原话「根本没有可读性」。
 * 所以：画布上一次只画**焦点**这一个概念的边，其余卡片压暗；
 * 想看全景就去文字清单（`DependencyStrip.vue`），那里 39 条是清楚的。
 */

import { computed, ref } from "vue";

import type { CanvasEdge } from "../lib/graph-model";

/** 清单里的一项。 */
export interface DepItem {
  id: string;
  label: string;
}

export interface DependencyFocusDeps {
  edges: () => CanvasEdge[];
  /** 行 id → 显示名（找不到就当它不在图上）。 */
  labelOf: (id: string) => string | undefined;
}

export function useDependencyFocus(deps: DependencyFocusDeps) {
  /** 指针悬停的卡片（临时焦点）。 */
  const hoverId = ref<string | null>(null);
  /** 点住钉下的卡片（持久焦点；再点一次取消）。 */
  const pinnedId = ref<string | null>(null);

  const focusId = computed(() => pinnedId.value ?? hoverId.value);

  function pin(id: string | null): void {
    pinnedId.value = pinnedId.value === id ? null : id;
  }

  function setHover(id: string | null): void {
    hoverId.value = id;
  }

  /** 每个概念指进来的前置名（卡片上「前置 N」的提示；与焦点无关，永远算）。 */
  const prereqLabels = computed(() => {
    const m = new Map<string, string[]>();
    for (const e of deps.edges()) {
      if (!e.overlay) continue;
      const label = deps.labelOf(e.target);
      if (!label) continue;
      const list = m.get(e.source) ?? [];
      list.push(label);
      m.set(e.source, list);
    }
    return m;
  });

  /** 焦点概念的名字（卡片上写「前置 N」时用不到，清单标题用）。 */
  const labelOfFocus = computed(() => {
    const id = focusId.value;
    return id ? (deps.labelOf(id) ?? id) : null;
  });

  /** 焦点概念的依赖清单（底栏文字版）。 */
  const focusDeps = computed(() => {
    const id = focusId.value;
    if (!id) return null;
    const pre: DepItem[] = [];
    const suc: DepItem[] = [];
    for (const e of deps.edges()) {
      if (!e.overlay) continue;
      if (e.target === id) {
        const label = deps.labelOf(e.source);
        if (label) pre.push({ id: e.source, label });
      } else if (e.source === id) {
        const label = deps.labelOf(e.target);
        if (label) suc.push({ id: e.target, label });
      }
    }
    return { id, label: deps.labelOf(id) ?? id, pre, suc };
  });

  /** 该亮的集合：焦点自己 + 它的直接前置/后继；null = 没有焦点（全都亮）。 */
  const litSet = computed(() => {
    const id = focusId.value;
    if (!id) return null;
    const keep = new Set<string>([id]);
    for (const e of deps.edges()) {
      if (!e.overlay) continue;
      if (e.source === id) keep.add(e.target);
      if (e.target === id) keep.add(e.source);
    }
    return keep;
  });

  return { pinnedId, focusId, pin, setHover, prereqLabels, labelOfFocus, focusDeps, litSet };
}
