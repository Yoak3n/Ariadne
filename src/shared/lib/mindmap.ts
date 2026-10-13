/**
 * 思维导图布局（XMind / Obsidian Canvas 那种「卡片铺在画布上」的排布）。
 *
 * 用在**知识图谱**（地图式，根在左、一层一条竖带）；会话画布不用这个——
 * 对话是时间线，用 `features/conversation/lib/conversation-layout.ts` 的竖向树干布局。
 *
 * 为什么自己写而不上力导向：设计 5.10 定的是**布局算一次存下来，不做每帧物理动画**。
 * 力导向每帧都要重算位置，既是性能黑洞（PDF 里那 2000 节点会烧掉整帧预算），
 * 也让卡片在你眼皮底下飘——笔记类软件里没人喜欢这个。
 *
 * 这里实现的是经典的 tidy tree（Reingold–Tilford 的简化版）：
 * - 横向：`x = depth * gapX`，一层一条竖带，天然不重叠
 * - 纵向：叶子按出现顺序占坑，父节点取孩子的**中位**，于是子树不会互相穿插
 *
 * 纯函数：不碰 Vue、不碰 IPC，输入树输出坐标。
 */

/** 布局输入：只认 id 与孩子，不认业务类型（图谱节点 / 支线都能用）。 */
export interface TreeLike {
  id: string;
  children: TreeLike[];
}

/** 一个已定位的节点。 */
export interface Placed {
  id: string;
  x: number;
  y: number;
  /** 层级（根 = 0）。 */
  depth: number;
  parent: string | null;
}

/** 布局结果。 */
export interface Layout {
  list: Placed[];
  byId: Map<string, Placed>;
  /** 内容包围盒（`fitView` 与 mini-map 要用）。 */
  width: number;
  height: number;
  /** 参与布局的节点总数（含被折叠掉的？不含——折叠的子树根本不进布局）。 */
  count: number;
}

/** 布局参数（单位 CSS 像素）。 */
export interface LayoutOpts {
  /** 层间距（相邻两层的 x 差）。 */
  gapX?: number;
  /** 叶子之间的纵向间距。 */
  gapY?: number;
}

/**
 * 算一棵（或一片）树的整齐布局。
 *
 * `roots` 是森林：多棵根并排铺下去，不会重叠。
 * 防御性处理环：`seen` 兜住重复 id，脏数据不至于把递归炸掉。
 */
export function tidyLayout(roots: TreeLike[], opts: LayoutOpts = {}): Layout {
  const gapX = opts.gapX ?? 240;
  const gapY = opts.gapY ?? 58;
  const list: Placed[] = [];
  const byId = new Map<string, Placed>();
  const seen = new Set<string>();
  /** 下一个叶子的槽位。 */
  let slot = 0;

  /** 返回本子树的纵向中心。 */
  function walk(node: TreeLike, depth: number, parent: string | null): number {
    seen.add(node.id);
    const kids = node.children.filter((c) => c && !seen.has(c.id));
    let y: number;
    if (kids.length === 0) {
      y = slot * gapY;
      slot += 1;
    } else {
      const centers = kids.map((c) => walk(c, depth + 1, node.id));
      y = (centers[0] + centers[centers.length - 1]) / 2;
    }
    const placed: Placed = { id: node.id, x: depth * gapX, y, depth, parent };
    list.push(placed);
    byId.set(node.id, placed);
    return y;
  }

  for (const root of roots) {
    if (!root || seen.has(root.id)) continue;
    walk(root, 0, null);
  }

  let width = 0;
  let height = 0;
  for (const p of list) {
    width = Math.max(width, p.x);
    height = Math.max(height, p.y);
  }
  return { list, byId, width, height, count: list.length };
}

/**
 * 折叠：把 `collapsed` 里的节点的孩子剪掉。
 *
 * 折叠要**在布局之前**做——布局跟着展开状态走，这才是导图软件的手感
 * （折起来，下面的卡片往上收；不是留着空位）。
 */
export function pruneTree(roots: TreeLike[], collapsed: ReadonlySet<string>): TreeLike[] {
  return roots.map(function cut(node): TreeLike {
    if (collapsed.has(node.id)) return { id: node.id, children: [] };
    return { id: node.id, children: node.children.map(cut) };
  });
}

/**
 * 按关键字过滤：留下命中节点**及其祖先**（祖先留着才知道它挂在哪）。
 *
 * 返回命中的 id 集合；没命中但有后代命中的祖先也在集合里。
 */
export function matchTree(roots: TreeLike[], hit: (id: string) => boolean): Set<string> {
  const keep = new Set<string>();
  function walk(node: TreeLike): boolean {
    let ok = hit(node.id);
    for (const child of node.children) {
      if (walk(child)) ok = true;
    }
    if (ok) keep.add(node.id);
    return ok;
  }
  for (const root of roots) walk(root);
  return keep;
}

/** 只留下 `keep` 里的节点（`matchTree` 的下半段）。 */
export function filterTree(roots: TreeLike[], keep: ReadonlySet<string>): TreeLike[] {
  const out: TreeLike[] = [];
  for (const root of roots) {
    if (!keep.has(root.id)) continue;
    out.push({ id: root.id, children: filterTree(root.children, keep) });
  }
  return out;
}
