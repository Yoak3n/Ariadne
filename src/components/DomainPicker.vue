<script setup lang="ts">
/** 领域选择器：只负责选择，不负责取数。 */

import type { DomainRow } from "../types";

defineProps<{
  domains: DomainRow[];
  current: string | null;
}>();

const emit = defineEmits<{ select: [name: string] }>();
</script>

<template>
  <select
    v-if="domains.length"
    class="picker"
    :value="current ?? ''"
    @change="emit('select', ($event.target as HTMLSelectElement).value)"
  >
    <option v-for="d in domains" :key="d.id" :value="d.name">
      {{ d.name }}
    </option>
  </select>
</template>

<style scoped>
.picker {
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--bg-soft);
  color: inherit;
  padding: 0.3em 0.6em;
  font-size: 0.9rem;
}
</style>
