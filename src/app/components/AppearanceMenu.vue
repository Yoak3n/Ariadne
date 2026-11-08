<script setup lang="ts">
/**
 * 外观设置：明暗三选一 + 配色三选一。
 *
 * 这是**应用级偏好**，不是某个功能的状态，所以放在 app shell；
 * 选择本身在 `shared/theme/useAppearance`（单例），这里只负责画出来。
 */

import { NButton, NPopover } from "naive-ui";

import { MODES, PALETTES } from "../../shared/theme/palettes";
import { useAppearance } from "../../shared/theme/useAppearance";

const props = withDefaults(
  defineProps<{ placement?: "bottom-end" | "right-start" | "right-end" }>(),
  { placement: "bottom-end" },
);

const { mode, palette, resolved, setMode, setPalette } = useAppearance();
</script>

<template>
  <NPopover
    trigger="click"
    :placement="props.placement"
    :show-arrow="false"
    content-style="padding: 0"
  >
    <template #trigger>
      <slot>
        <NButton size="small">外观</NButton>
      </slot>
    </template>

    <div class="appearance">
      <section class="appearance__sec">
        <h4 class="appearance__title">明暗</h4>
        <div class="appearance__modes">
          <button
            v-for="item in MODES"
            :key="item.id"
            type="button"
            class="appearance__mode"
            :class="{ 'appearance__mode--on': mode === item.id }"
            :aria-pressed="mode === item.id"
            @click="setMode(item.id)"
          >
            {{ item.label }}
          </button>
        </div>
      </section>

      <section class="appearance__sec">
        <h4 class="appearance__title">配色</h4>
        <button
          v-for="item in PALETTES"
          :key="item.id"
          type="button"
          class="appearance__palette"
          :class="{ 'appearance__palette--on': palette === item.id }"
          :aria-pressed="palette === item.id"
          @click="setPalette(item.id)"
        >
          <span class="appearance__swatch" :style="{ background: item.swatch[resolved] }" />
          <span class="appearance__body">
            <span class="appearance__name">{{ item.label }}</span>
            <span class="appearance__hint">{{ item.hint }}</span>
          </span>
          <span v-if="palette === item.id" class="appearance__check">✓</span>
        </button>
      </section>
    </div>
  </NPopover>
</template>

<style scoped>
.appearance {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  width: 18rem;
}
.appearance__sec {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.appearance__title {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.04em;
  margin: 0;
}

.appearance__modes {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  display: flex;
  gap: var(--sp-0);
  padding: var(--sp-0);
}
.appearance__mode {
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  cursor: pointer;
  flex: 1;
  font-size: var(--fs-sm);
  padding: var(--sp-1) var(--sp-2);
}
.appearance__mode:hover {
  background: var(--bg-hover);
  color: var(--fg);
}
.appearance__mode--on {
  background: var(--bg-soft);
  box-shadow: var(--shadow-card);
  color: var(--accent);
  font-weight: 600;
}

.appearance__palette {
  align-items: center;
  background: none;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--fg);
  cursor: pointer;
  display: flex;
  gap: var(--sp-2);
  padding: var(--sp-2);
  text-align: left;
  width: 100%;
}
.appearance__palette:hover {
  background: var(--bg-hover);
}
.appearance__palette--on {
  background: var(--bg-soft);
  border-color: var(--accent);
}
.appearance__swatch {
  border: 1px solid var(--line);
  border-radius: 50%;
  flex: 0 0 auto;
  height: 1.1rem;
  width: 1.1rem;
}
.appearance__body {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}
.appearance__name {
  font-size: var(--fs-md);
  font-weight: 600;
}
.appearance__hint {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}
.appearance__check {
  color: var(--accent);
  flex: 0 0 auto;
  font-weight: 600;
}
</style>
