/**
 * 画布视口适配：内容尺寸 + 视口尺寸 → 位移与缩放。
 *
 * 纯函数（不碰 Vue / Vue Flow），所以能直接单测——这段maths 之前埋在组件里，
 * 一旦算错只能靠肉眼看画布，而画布恰恰是最难用眼睛判断对错的东西。
 *
 * 横向默认**左对齐**而不是居中：会话树与知识图谱都是「根在左、分支往右长」，
 * 只有一个根时居中会让卡片漂在正中一大片空白里，既看不出该往哪长，也浪费画布。
 * 纵向仍然居中（树是左右生长的，纵向居中才平）。
 */

/** 适配输入。 */
export interface FitInput {
  /** 内容包围盒（所有节点的 x / y 最大值；左对齐时不减最小值）。 */
  contentWidth: number;
  contentHeight: number;
  /** 视口尺寸（元素 `clientWidth` / `clientHeight`）。 */
  viewWidth: number;
  viewHeight: number;
  /** 四周留白，默认 32。 */
  pad?: number;
  /** 横向对齐，默认 `left`（导图习惯：根在左）。 */
  align?: "left" | "center";
  /** 最大缩放，默认 1（放大只会让卡片变糊，没好处）。 */
  maxScale?: number;
  /** 最小缩放，默认 0.15（再小就纯属看不清了）。 */
  minScale?: number;
}

/** 适配结果：直接写进 `translate(...) scale(...)`。 */
export interface FitResult {
  scale: number;
  x: number;
  y: number;
}

/** 算一次视口适配。 */
export function fitViewport(input: FitInput): FitResult {
  const pad = input.pad ?? 32;
  const maxScale = input.maxScale ?? 1;
  const minScale = input.minScale ?? 0.15;
  const align = input.align ?? "left";
  const { contentWidth: cw, contentHeight: ch, viewWidth: vw, viewHeight: vh } = input;

  // 尺寸还没量出来（首帧、抽屉关着、元素被隐藏）时**不猜**：返回恒等变换。
  // 这里以前会按 0 宽算出负缩放，把整张画布翻过来——首帧量不到宽度就是这么坏的。
  if (vw <= 0 || vh <= 0 || cw <= 0 || ch <= 0) {
    return { scale: 1, x: pad, y: pad };
  }

  const raw = Math.min((vw - pad * 2) / cw, (vh - pad * 2) / ch, maxScale);
  // 窄视口下 `(vw - pad*2)` 可能为负；夹到下限，绝不返回负缩放。
  const scale = Math.max(minScale, raw);
  const x = align === "left" ? pad : (vw - cw * scale) / 2;
  const y = (vh - ch * scale) / 2;
  return { scale, x, y };
}
