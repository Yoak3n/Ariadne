<script setup lang="ts">
/** 库路径输入：开发期把前端指向 runs/ 下的状态库。 */

import { ref, watch } from "vue";

const props = defineProps<{ current: string }>();
const emit = defineEmits<{ use: [path: string] }>();

const draft = ref(props.current);

watch(
  () => props.current,
  (v) => {
    draft.value = v;
  },
);

function submit(): void {
  emit("use", draft.value);
}
</script>

<template>
  <form class="db" @submit.prevent="submit">
    <input
      v-model="draft"
      class="db__input"
      spellcheck="false"
      placeholder="学习状态库路径（如 runs/state-Python.db）"
      aria-label="学习状态库路径"
    />
    <button class="db__btn" type="submit">载入</button>
  </form>
</template>

<style scoped>
.db {
  display: flex;
  gap: 0.35rem;
  margin-left: auto;
  max-width: 52%;
}
.db__input {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  font-family: var(--mono);
  font-size: 0.75rem;
  min-width: 18rem;
  padding: 0.3em 0.6em;
}
.db__btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  cursor: pointer;
  font-size: 0.78rem;
  padding: 0.3em 0.7em;
}
.db__btn:hover {
  border-color: var(--accent);
}
</style>
