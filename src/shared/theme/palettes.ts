/**
 * 外观选择的**数据与持久化**：明暗三档 + 配色三套。
 *
 * 颜色本身一个字都不在这里——真值在 `shared/styles/palette.css`；
 * 这里只负责「有哪些选择、上次选了哪个、怎么落到 `<html>` 上」。
 * 这样换色只改 CSS，不会出现 JS 与 CSS 各存一份色值的漂移。
 *
 * 存 `localStorage` 的理由与分栏比例相同：这是本机观感偏好，不是学习状态，
 * 也不该进配置文件（配置文件放外部服务接入）。
 */

/** 明暗选择（`system` = 跟操作系统）。 */
export type ThemeMode = "system" | "light" | "dark";

/** 实际生效的明暗。 */
export type ResolvedMode = "light" | "dark";

/** 配色 id（与 `palette.css` 的 `data-palette` 一一对应）。 */
export type PaletteId = "paper" | "indigo" | "graphite";

/** 一套配色的说明与选择器预览色。 */
export interface PaletteSpec {
  id: PaletteId;
  label: string;
  /** 一句话说清它适合什么。 */
  hint: string;
  /** 选择器上的小圆点（只用于预览；真值仍以 palette.css 为准）。 */
  swatch: Record<ResolvedMode, string>;
}

/** 配色清单：第一项是默认。原绿已按用户决定移除。 */
export const PALETTES: PaletteSpec[] = [
  {
    id: "paper",
    label: "暖纸",
    hint: "米白底、赭石主色，适合长时间读正文",
    swatch: { light: "#a9502b", dark: "#e08a5a" },
  },
  {
    id: "indigo",
    label: "靛蓝",
    hint: "冷白底、靛蓝主色，界面更克制",
    swatch: { light: "#3b63d4", dark: "#7d9aff" },
  },
  {
    id: "graphite",
    label: "石墨",
    hint: "中性高对比，彩色只留给状态",
    swatch: { light: "#45546b", dark: "#a7b4c6" },
  },
];

/** 明暗清单。 */
export const MODES: Array<{ id: ThemeMode; label: string }> = [
  { id: "system", label: "跟随系统" },
  { id: "light", label: "浅色" },
  { id: "dark", label: "深色" },
];

/** 缺省配色（用户 2026-10-20 定：暖纸）。 */
export const DEFAULT_PALETTE: PaletteId = "paper";
/** 缺省明暗：跟随系统。 */
export const DEFAULT_MODE: ThemeMode = "system";

const MODE_KEY = "ariadne.theme.mode";
const PALETTE_KEY = "ariadne.theme.palette";

/** 读上次的明暗选择；没存过 / 值不认识就跟随系统。 */
export function loadMode(): ThemeMode {
  try {
    const raw = window.localStorage.getItem(MODE_KEY);
    return raw === "light" || raw === "dark" || raw === "system" ? raw : DEFAULT_MODE;
  } catch {
    return DEFAULT_MODE;
  }
}

/** 读上次的配色；没存过 / 值不认识就回缺省。 */
export function loadPalette(): PaletteId {
  try {
    const raw = window.localStorage.getItem(PALETTE_KEY);
    return PALETTES.some((p) => p.id === raw) ? (raw as PaletteId) : DEFAULT_PALETTE;
  } catch {
    return DEFAULT_PALETTE;
  }
}

/** 记下明暗选择（存不了只影响下次记住，不打断本次）。 */
export function saveMode(mode: ThemeMode): void {
  try {
    window.localStorage.setItem(MODE_KEY, mode);
  } catch {
    // 忽略：localStorage 不可用时按本次选择生效
  }
}

/** 记下配色选择。 */
export function savePalette(palette: PaletteId): void {
  try {
    window.localStorage.setItem(PALETTE_KEY, palette);
  } catch {
    // 同上
  }
}

/** 系统现在是不是深色（只读媒体查询，不缓存）。 */
export function systemPrefersDark(): boolean {
  return window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
}

/** `system` 解析成实际明暗。 */
export function resolveMode(mode: ThemeMode, systemDark: boolean): ResolvedMode {
  if (mode === "system") return systemDark ? "dark" : "light";
  return mode;
}

/** 把选择落到 `<html>`：CSS 靠这两个属性选调色板。 */
export function applyAppearance(mode: ResolvedMode, palette: PaletteId): void {
  const root = document.documentElement;
  root.dataset.mode = mode;
  root.dataset.palette = palette;
  // 原生滚动条、输入控件也跟着明暗走
  root.style.colorScheme = mode;
}

/**
 * 挂载前先落一次：避免深色系统下首屏闪白。
 *
 * 在 `main.ts` 的 `createApp` 之前调用；组件里的 `useAppearance` 会接管后续切换。
 */
export function applyInitialAppearance(): void {
  applyAppearance(resolveMode(loadMode(), systemPrefersDark()), loadPalette());
}
