/**
 * 承载量基准的**合成负载**（设计 5.10 的 spike 用）。
 *
 * 负载要贴设计的指标：
 * - 文档：2000 个正文块，每块平均 500 字 markdown、**含代码块**（代码块是排版最贵的公民）
 * - 画布：2000 节点 + 50 展开叶子；布局**确定性**算一次（设计：不做每帧物理动画）
 *
 * 用固定种子生成：同一份负载每次跑都一样，数字才能横向比较。
 */

import type { DocBlock } from "../../shared/types";

export type { DocBlock };

/** 线性同余伪随机（固定种子 → 可复现的负载）。 */
function rng(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 0x100000000;
  };
}

const TERMS = ["闭包", "装饰器", "生成器", "迭代器协议", "一等函数", "可变与不可变", "上下文管理器协议"];
const PHRASES = [
  "名字是贴在对象上的标签，不是装东西的盒子",
  "赋值是重新绑定，不是修改对象本身",
  "函数把外层名字的绑定一起带走，生命期超出作用域",
  "不可变对象可以被安全共享，可变对象不行",
  "惰性求值把「算」推迟到真正需要的那一刻",
];

/** 造一个约 `chars` 字的 markdown 块：标题 + 列表 + 代码块 + 段落。 */
function blockMarkdown(rnd: () => number, chars: number): string {
  const pick = <T,>(arr: T[]): T => arr[Math.floor(rnd() * arr.length)];
  const out: string[] = [];
  out.push(`## ${pick(TERMS)}：先看结论`);
  out.push("");
  out.push(`**一句话**：${pick(PHRASES)}。`);
  out.push("");
  out.push("### 关键点");
  for (let i = 0; i < 3; i++) {
    out.push(`${i + 1}. ${pick(PHRASES)}——${pick(TERMS)} 是它的前置。`);
  }
  out.push("");
  out.push("```python");
  out.push("def deco(f):");
  out.push("    def wrapper(*args, **kwargs):");
  out.push("        return f(*args, **kwargs)");
  out.push("    return wrapper");
  out.push("```");
  out.push("");
  // 补到目标长度（约 500 字）
  while (out.join("\n").length < chars) {
    out.push(`${pick(PHRASES)}；这一条与 ${pick(TERMS)} 相关，值得单独记一张卡。`);
    out.push("");
  }
  return out.join("\n");
}

/** 造 `count` 个正文块。 */
export function generateBlocks(count: number, charsEach = 500): DocBlock[] {
  const rnd = rng(20261002);
  const blocks: DocBlock[] = [];
  for (let i = 0; i < count; i++) {
    const assistant = i % 2 === 1;
    blocks.push({
      id: `blk-${i}`,
      role: assistant ? "assistant" : "user",
      title: `第 ${i + 1} 轮 · ${assistant ? "主干" : "你"}`,
      markdown: blockMarkdown(rnd, charsEach),
    });
  }
  return blocks;
}

/** 一个画布节点（已带确定性布局坐标）。 */
export interface GraphNode {
  id: string;
  label: string;
  parent: string | null;
  /** 层级（1 = 根）。 */
  depth: number;
  x: number;
  y: number;
  /** 摘要行（LOD 在中等缩放下显示它）。 */
  summary: string;
}

/** 画布负载：`count` 个节点 + 其边。 */
export interface GraphFixture {
  nodes: GraphNode[];
  edges: Array<{ id: string; source: string; target: string }>;
}

/**
 * 造一棵确定性的宽树（`count` 个节点，深度 4）。
 *
 * 布局是**纯几何**（按层分带 + 叶子均分），不是力导向——设计明确「不做每帧物理动画」，
 * 布局算一次存下来。
 */
export function generateGraph(count: number, width = 4000): GraphFixture {
  const nodes: GraphNode[] = [];
  const edges: GraphFixture["edges"] = [];
  // 一级 7 个分支，其余按每层 6 叉铺开，直到够数
  const levels: string[][] = [];
  const rootId = "n0";
  nodes.push({ id: rootId, label: "Python", parent: null, depth: 1, x: 0, y: 0, summary: "领域根" });
  levels.push([rootId]);

  let next = 1;
  let depth = 2;
  // 一直铺到够数为止（上限只是防御，实际由 `nodes.length < count` 收口）
  while (nodes.length < count && depth <= 8) {
    const parents = levels[depth - 2];
    const fanout = depth === 2 ? 7 : 6;
    const current: string[] = [];
    for (const parent of parents) {
      for (let k = 0; k < fanout && nodes.length < count; k++) {
        const id = `n${next++}`;
        nodes.push({
          id,
          label: `${id} 节点`,
          parent,
          depth,
          x: 0,
          y: 0,
          summary: `第 ${depth} 层的第 ${k + 1} 个节点`,
        });
        edges.push({ id: `e-${parent}-${id}`, source: parent, target: id });
        current.push(id);
      }
    }
    levels.push(current);
    depth += 1;
  }

  // 确定性布局：每层一条水平带，同层按序号均分
  const byDepth = new Map<number, GraphNode[]>();
  for (const n of nodes) {
    const list = byDepth.get(n.depth) ?? [];
    list.push(n);
    byDepth.set(n.depth, list);
  }
  for (const [d, list] of byDepth) {
    list.forEach((n, i) => {
      n.x = (width / (list.length + 1)) * (i + 1);
      n.y = (d - 1) * 260;
    });
  }
  return { nodes, edges };
}
