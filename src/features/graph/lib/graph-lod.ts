/**
 * 结构管道的**业务层**：LOD 决策 + 视口裁剪（设计 5.10）。
 *
 * 这一层只认 node/edge model，不认任何渲染后端——所以换 Vue Flow / WebGL 都不用改它
 * （设计 5.10 的第 4 层防御：渲染后端可替换）。
 *
 * 关键认知：**光做视口裁剪不够**。缩到最小时整棵树都在视口里，2000 个点全要画，
 * 「同屏 = O(展开状态)」就破了。所以 LOD 必须是**结构性**的——按缩放档位限制
 * **画到第几层**，低缩放只画分支聚合。这样任何缩放下的同屏节点数都有**上界**，
 * 与历史总量无关。
 */

/**
 * 视口变换（与渲染后端的 transform 同构：屏幕 = 世界 × zoom + 平移）。
 */
export interface ViewTransform {
  x: number;
  y: number;
  zoom: number;
}

/**
 * 参与 LOD 决策的最小形状。
 *
 * 刻意不依赖 `fixtures` 的合成负载类型——真实图谱（`mindmap` 产出的坐标）
 * 与基准负载都满足它，业务层因此不必认识任何一方的具体类型。
 */
export interface LodNode {
  id: string;
  x: number;
  y: number;
  label: string;
  summary: string;
  depth: number;
}

/** 画布可视尺寸（CSS 像素）。 */
export interface ViewSize {
  w: number;
  h: number;
}

/** 缩放的四个档位。 */
export type LodLevel = "branch" | "cluster" | "node" | "detail";

/** 档位 → 最深层级（`detail` 画全部）。 */
const MAX_DEPTH: Record<LodLevel, number> = {
  branch: 2,
  cluster: 3,
  node: 4,
  detail: Number.POSITIVE_INFINITY,
};

/** 缩放 → 档位。阈值是 spike 调出来的（见 `runs/` 的基准结果）。 */
export function lodOf(zoom: number): LodLevel {
  if (zoom < 0.25) return "branch";
  if (zoom < 0.6) return "cluster";
  if (zoom < 1.0) return "node";
  return "detail";
}

/** 一个待渲染的节点（渲染后端只认这个）。 */
export interface RenderNode {
  id: string;
  /** 世界坐标（布局是算一次存下来的，不做每帧物理）。 */
  x: number;
  y: number;
  label: string;
  summary: string;
  depth: number;
  /** 是否画细节（标签 + 摘要行）；false = 只画一个点。 */
  detail: boolean;
}

/** 裁剪结果 + 这次用了哪个档位（基准面板要报出来）。 */
export interface VisibleSet {
  list: RenderNode[];
  level: LodLevel;
  /** 该档位允许画到第几层。 */
  maxDepth: number;
  /** 模型里的总节点数（对照用：同屏数应当远小于它）。 */
  total: number;
}

/** 视口外的余量（CSS 像素）：留一点，平移时不会看到边缘空白再补。 */
const MARGIN = 160;

/**
 * 选出该渲染的节点：**先按 LOD 限层，再按视口裁**。
 *
 * `expanded` 里的节点无视档位（用户展开的叶子必须画细节），但仍要过视口裁剪。
 */
export function visibleNodes(
  nodes: LodNode[],
  view: ViewTransform,
  size: ViewSize,
  expanded: ReadonlySet<string>,
): VisibleSet {
  const level = lodOf(view.zoom);
  const maxDepth = MAX_DEPTH[level];
  const list: RenderNode[] = [];
  const left = -MARGIN;
  const top = -MARGIN;
  const right = size.w + MARGIN;
  const bottom = size.h + MARGIN;

  for (const n of nodes) {
    const isExpanded = expanded.has(n.id);
    if (!isExpanded && n.depth > maxDepth) continue;
    const sx = n.x * view.zoom + view.x;
    const sy = n.y * view.zoom + view.y;
    if (sx < left || sx > right || sy < top || sy > bottom) continue;
    list.push({
      id: n.id,
      x: n.x,
      y: n.y,
      label: n.label,
      summary: n.summary,
      depth: n.depth,
      // 细节档位下画字；展开的叶子永远画细节
      detail: isExpanded || level === "detail",
    });
  }
  return { list, level, maxDepth, total: nodes.length };
}
