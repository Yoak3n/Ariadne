/**
 * 可拖分栏的比例：夹取 + `localStorage` 读写。
 *
 * 会话（树 : 正文）与费曼检查（输入 : 判定）共用这一份；
 * 存储键由调用方给，两处比例互不影响。
 * 放 `shared/` 的理由：两个功能都用（见 AGENTS.md 的 shared 准入）。
 */

/** 夹到 [min, max]；非法值回落到 fallback。 */
export function clampRatio(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, value));
}

/** 读上次拖过的比例；没存过 / 读不动就回缺省。 */
export function loadRatio(
  key: string,
  fallback: number,
  min: number,
  max: number,
): number {
  try {
    const raw = window.localStorage.getItem(key);
    return raw === null ? fallback : clampRatio(Number(raw), min, max, fallback);
  } catch {
    return fallback;
  }
}

/** 记下这次拖到的比例（拖动结束时写一次，不跟每一帧）。 */
export function saveRatio(key: string, value: number, min: number, max: number): void {
  try {
    window.localStorage.setItem(key, String(clampRatio(value, min, max, value)));
  } catch {
    // 存不了只影响「下次记住」，不打断这次拖动
  }
}
