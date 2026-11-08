/**
 * 外观状态（单例）：明暗 + 配色，给 `<NConfigProvider>` 与侧栏「外观」共用。
 *
 * 颜色真值只有一个来源——`palette.css`。这里在属性落下去之后把 CSS 变量读回来，
 * 再覆盖给 Naive（按钮、输入框、下拉、标签页才会跟着换色）。
 * 如果反过来在 TS 里再写一份色值，两边迟早会漂移。
 *
 * 单例放在模块级：`App` 与 `AppearanceMenu` 拿到的是同一份选择，不需要 prop 透传。
 */

import { darkTheme, type GlobalTheme, type GlobalThemeOverrides } from "naive-ui";
import { computed, ref, shallowRef, watch, watchEffect } from "vue";

import { hoverColor, pressedColor } from "./color";
import {
  applyAppearance,
  loadMode,
  loadPalette,
  resolveMode,
  saveMode,
  savePalette,
  systemPrefersDark,
  type PaletteId,
  type ResolvedMode,
  type ThemeMode,
} from "./palettes";

/** 需要读回的颜色 / 阴影变量（与 palette.css 的语义角色一致）。 */
const TOKENS = [
  "--fg",
  "--fg-dim",
  "--fg-faint",
  "--line",
  "--divider",
  "--accent",
  "--ok",
  "--info",
  "--warning",
  "--error",
  "--bg",
  "--bg-soft",
  "--bg-raised",
  "--bg-hover",
  "--shadow-1",
  "--shadow-2",
] as const;

/** 读当前 `<html>` 上生效的变量值（调用前必须已经把属性落下去）。 */
function readTokens(): Record<string, string> {
  const style = getComputedStyle(document.documentElement);
  const out: Record<string, string> = {};
  for (const name of TOKENS) out[name] = style.getPropertyValue(name).trim();
  return out;
}

/** 一档状态色的三件套（基础 / 悬停 / 按下）。 */
function statusPair(color: string, dark: boolean) {
  return {
    color,
    hover: hoverColor(color, dark),
    pressed: pressedColor(color, dark),
    suppl: hoverColor(color, dark),
  };
}

/** 把 CSS 变量翻译成 Naive 的 common 覆盖。 */
function buildOverrides(dark: boolean): GlobalThemeOverrides {
  const t = readTokens();
  const get = (name: string, fallback: string): string => t[name] || fallback;

  const accent = get("--accent", dark ? "#e08a5a" : "#a9502b");
  const ok = get("--ok", dark ? "#6fc493" : "#2f7d52");
  const info = get("--info", dark ? "#79b8d8" : "#2c6e93");
  const warning = get("--warning", dark ? "#e0b16a" : "#9a6a12");
  const error = get("--error", dark ? "#e58a8f" : "#b23a45");

  const primary = statusPair(accent, dark);
  const success = statusPair(ok, dark);
  const infoPair = statusPair(info, dark);
  const warningPair = statusPair(warning, dark);
  const errorPair = statusPair(error, dark);

  return {
    common: {
      primaryColor: primary.color,
      primaryColorHover: primary.hover,
      primaryColorPressed: primary.pressed,
      primaryColorSuppl: primary.suppl,
      successColor: success.color,
      successColorHover: success.hover,
      successColorPressed: success.pressed,
      successColorSuppl: success.suppl,
      infoColor: infoPair.color,
      infoColorHover: infoPair.hover,
      infoColorPressed: infoPair.pressed,
      infoColorSuppl: infoPair.suppl,
      warningColor: warningPair.color,
      warningColorHover: warningPair.hover,
      warningColorPressed: warningPair.pressed,
      warningColorSuppl: warningPair.suppl,
      errorColor: errorPair.color,
      errorColorHover: errorPair.hover,
      errorColorPressed: errorPair.pressed,
      errorColorSuppl: errorPair.suppl,

      textColorBase: get("--fg", "#2b2722"),
      textColor1: get("--fg", "#2b2722"),
      textColor2: get("--fg-dim", "#6d6458"),
      textColor3: get("--fg-faint", "#9b9184"),
      textColorDisabled: get("--fg-faint", "#9b9184"),
      placeholderColor: get("--fg-faint", "#9b9184"),
      iconColor: get("--fg-dim", "#6d6458"),
      closeIconColor: get("--fg-dim", "#6d6458"),

      borderColor: get("--line", "#ded4c4"),
      dividerColor: get("--divider", "#ece4d7"),
      bodyColor: get("--bg", "#f6f1e7"),
      cardColor: get("--bg-soft", "#fffdf8"),
      modalColor: get("--bg-raised", "#fffefb"),
      popoverColor: get("--bg-raised", "#fffefb"),
      tableColor: get("--bg-soft", "#fffdf8"),
      inputColor: get("--bg-soft", "#fffdf8"),
      hoverColor: get("--bg-hover", "#ede5d8"),
      pressedColor: get("--bg-hover", "#ede5d8"),

      boxShadow1: get("--shadow-1", "0 2px 8px rgba(0, 0, 0, 0.12)"),
      boxShadow2: get("--shadow-2", "0 6px 24px rgba(0, 0, 0, 0.18)"),
      boxShadow3: get("--shadow-2", "0 6px 24px rgba(0, 0, 0, 0.18)"),

      fontFamily: 'Inter, "Segoe UI", "Microsoft YaHei", sans-serif',
      fontSize: "14px",
      fontSizeMini: "11px",
      fontSizeTiny: "11px",
      fontSizeSmall: "12px",
      fontSizeMedium: "14px",
      fontSizeLarge: "16px",
      fontSizeHuge: "20px",
      lineHeight: "1.6",
      borderRadius: "6px",
      borderRadiusSmall: "4px",
      fontWeightStrong: "600",
    },
  };
}

const mode = ref<ThemeMode>(loadMode());
const palette = ref<PaletteId>(loadPalette());
const systemDark = ref(systemPrefersDark());

/** 系统明暗变化只在「跟随系统」时影响结果，但监听一直挂着即可。 */
const media = window.matchMedia?.("(prefers-color-scheme: dark)");
media?.addEventListener("change", (event) => {
  systemDark.value = event.matches;
});

const resolved = computed<ResolvedMode>(() => resolveMode(mode.value, systemDark.value));
const theme = computed<GlobalTheme | null>(() => (resolved.value === "dark" ? darkTheme : null));
const themeOverrides = shallowRef<GlobalThemeOverrides>({});

/**
 * 副作用只启动一次，且**必须等到组件 setup**（此时样式已经注入）。
 *
 * 不能放在模块顶层：`App.vue` 被导入时就会执行，而 `palette.css` 还没进去，
 * `getComputedStyle` 只能读到空值，首帧的 Naive 控件会拿回退色。
 */
let started = false;

function ensureStarted(): void {
  if (started) return;
  started = true;

  /** 先落属性、再读变量：顺序反了会读到上一套配色。 */
  watchEffect(() => {
    const currentMode = resolved.value;
    applyAppearance(currentMode, palette.value);
    themeOverrides.value = buildOverrides(currentMode === "dark");
  });

  watch(mode, saveMode);
  watch(palette, savePalette);
}

/** 外观状态与两个 setter（组件只通过它改选择）。 */
export function useAppearance() {
  ensureStarted();

  return {
    mode,
    palette,
    resolved,
    theme,
    themeOverrides,
    setMode: (next: ThemeMode): void => {
      mode.value = next;
    },
    setPalette: (next: PaletteId): void => {
      palette.value = next;
    },
  };
}
