/**
 * 把 CSS 变量解析出来的颜色做一点混合，供 Naive 的 hover / pressed 派生用。
 *
 * Naive 的 `themeOverrides` 只给基础色时，悬停 / 按下会继续用它自己的默认绿色调；
 * 所以这里显式算出浅一档 / 深一档。输入来自 `getComputedStyle`，通常是
 * `rgb(r, g, b)` 或 `rgba(r, g, b, a)`，同时兼容十六进制字面值。
 */

type RGB = [number, number, number];

/** 解析 `rgb()` / `rgba()` / `#rgb` / `#rrggbb`；认不出返回 null。 */
function parse(value: string): RGB | null {
  const text = value.trim();
  const fn = /^rgba?\(([^)]+)\)$/i.exec(text);
  if (fn) {
    const parts = fn[1].split(",").map((p) => Number.parseFloat(p.trim()));
    if (parts.length >= 3 && parts.slice(0, 3).every((n) => Number.isFinite(n))) {
      return [parts[0], parts[1], parts[2]];
    }
    return null;
  }
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text);
  if (hex) {
    const body = hex[1];
    const full =
      body.length === 3
        ? body
            .split("")
            .map((c) => c + c)
            .join("")
        : body;
    return [
      Number.parseInt(full.slice(0, 2), 16),
      Number.parseInt(full.slice(2, 4), 16),
      Number.parseInt(full.slice(4, 6), 16),
    ];
  }
  return null;
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

/** `from` 向 `to` 混 `weight`（0～1），返回 `rgb(...)`。 */
export function mix(from: string, to: string, weight: number): string {
  const a = parse(from);
  const b = parse(to);
  if (!a || !b) return from;
  const w = Math.max(0, Math.min(1, weight));
  const [r, g, bl] = a;
  const [r2, g2, b2] = b;
  return `rgb(${clampByte(r + (r2 - r) * w)}, ${clampByte(g + (g2 - g) * w)}, ${clampByte(
    bl + (b2 - bl) * w,
  )})`;
}

/** 悬停色：浅色主题提亮，深色主题也提亮（与 Naive 默认观感一致）。 */
export function hoverColor(color: string, dark: boolean): string {
  return mix(color, "#ffffff", dark ? 0.18 : 0.14);
}

/** 按下色：向黑混一点。 */
export function pressedColor(color: string, dark: boolean): string {
  return mix(color, "#000000", dark ? 0.14 : 0.12);
}
