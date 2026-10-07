/**
 * 承载量基准的**测量骨架**（设计 5.10 的 spike 用）。
 *
 * 不碰 Vue、不碰 IPC——一个 rAF 循环 + 帧时长统计，够回答「这个负载撑不撑得住 55fps」。
 * 记录 `document.hasFocus()` / `visibilityState`：后台窗口的 rAF 会被节流到 ~1fps，
 * 那种数据是假的，必须能一眼看出来。
 */

/** 一帧的时长分布。 */
export interface FrameStats {
  /** 采到的帧数。 */
  frames: number;
  /** 实际采样时长（毫秒）。 */
  ms: number;
  /** 平均 fps。 */
  fps: number;
  /** 中位帧时长（毫秒）。 */
  p50: number;
  /** 95 分位帧时长。 */
  p95: number;
  /** 最差一帧（毫秒）。 */
  worst: number;
  /** 掉帧数（超过 60Hz 一帧预算 16.7ms 的帧）。 */
  jank: number;
}

/** 一次测量的环境快照（数据可信度的前提）。 */
export interface RunEnv {
  /** 窗口是否有焦点（没焦点时 rAF 被节流，数据无效）。 */
  focused: boolean;
  /** 页面可见性。 */
  visibility: string;
  /** 设备像素比。 */
  dpr: number;
  /** 视口尺寸。 */
  viewport: string;
}

/** 采集当前环境。 */
export function runEnv(): RunEnv {
  return {
    focused: document.hasFocus(),
    visibility: document.visibilityState,
    dpr: window.devicePixelRatio,
    viewport: `${window.innerWidth}x${window.innerHeight}`,
  };
}

/**
 * 跑 `durationMs` 毫秒的帧时长采样。
 *
 * `onFrame` 每帧被调用一次（用它驱动交互：滚一屏、平移一次），
 * 所以量到的是**交互期间**的帧率，而不是静止画面的帧率。
 */
export function measureFrames(opts: {
  durationMs: number;
  onFrame?: (elapsedMs: number) => void;
}): Promise<FrameStats> {
  return new Promise((resolve) => {
    const deltas: number[] = [];
    let last = performance.now();
    const start = last;

    const tick = (now: number): void => {
      const dt = now - last;
      last = now;
      const elapsed = now - start;
      // 第一帧的 dt 从 rAF 起算，含调度延迟，扔掉
      if (deltas.length > 0 || elapsed > 0) {
        deltas.push(dt);
      }
      opts.onFrame?.(elapsed);
      if (elapsed < opts.durationMs) {
        requestAnimationFrame(tick);
        return;
      }
      resolve(summarize(deltas, elapsed));
    };
    requestAnimationFrame(tick);
  });
}

/** 帧时长数组 → 统计。 */
export function summarize(deltas: number[], ms: number): FrameStats {
  if (!deltas.length) {
    return { frames: 0, ms, fps: 0, p50: 0, p95: 0, worst: 0, jank: 0 };
  }
  const sorted = [...deltas].sort((a, b) => a - b);
  const at = (q: number): number => sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
  return {
    frames: deltas.length,
    ms,
    fps: (deltas.length / ms) * 1000,
    p50: at(0.5),
    p95: at(0.95),
    worst: sorted[sorted.length - 1],
    jank: deltas.filter((d) => d > 16.7).length,
  };
}

/** JS 堆用量（MB）；WebView2 不给精确值时返回 null。 */
export function heapMb(): number | null {
  const perf = performance as Performance & { memory?: { usedJSHeapSize: number } };
  const used = perf.memory?.usedJSHeapSize;
  return typeof used === "number" ? used / 1024 / 1024 : null;
}

/** 首屏时间：首次内容绘制 + DOM 就绪（相对导航起点，含 Tauri 注入前后的前端启动）。 */
export function bootMs(): { fcp: number | null; domReady: number | null; now: number } {
  const paint = performance.getEntriesByType("paint").find((e) => e.name === "first-contentful-paint");
  const nav = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined;
  return {
    fcp: paint ? Math.round(paint.startTime) : null,
    domReady: nav ? Math.round(nav.domContentLoadedEventEnd) : null,
    now: Math.round(performance.now()),
  };
}

/** 一行结果文本（基准面板把它渲染出来，UIA 直接读）。 */
export function formatStats(label: string, s: FrameStats): string {
  return (
    `${label}: ${s.fps.toFixed(1)}fps  帧=${s.frames}  p50=${s.p50.toFixed(1)}ms  ` +
    `p95=${s.p95.toFixed(1)}ms  最差=${s.worst.toFixed(1)}ms  掉帧=${s.jank}`
  );
}
