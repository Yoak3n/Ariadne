<script setup lang="ts">
/**
 * 修订方案预览：改动清单 + 干跑结果。纯展示，不发命令。
 */
import { computed } from "vue";

import type { RevisionPlanResult } from "../../shared/types";

const props = defineProps<{ plan: RevisionPlanResult }>();

const counts = computed(() => {
  const proposal = props.plan.proposal;
  return {
    added: proposal.add_nodes.length,
    moved: proposal.move_nodes.length,
    renamed: proposal.rename_nodes.length,
    retired: proposal.retire_nodes.length,
    edges: proposal.add_edges.length,
    specs: proposal.specs.length,
  };
});
const changeCount = computed(
  () =>
    counts.value.added +
    counts.value.moved +
    counts.value.renamed +
    counts.value.retired +
    counts.value.edges +
    counts.value.specs,
);

function list(items: string[]): string {
  return items.length ? items.join("、") : "（空）";
}

function placement(kind: string, reference: string | null): string {
  if (kind === "first") return "排最前";
  if (kind === "last") return "排最后";
  return `在《${reference ?? "?"}》${kind === "before" ? "前" : "后"}`;
}
</script>

<template>
  <section class="changes">
    <p class="changes__summary">
      方案：加 {{ counts.added }} / 移 {{ counts.moved }} / 改名 {{ counts.renamed }} /
      撤下 {{ counts.retired }} / 边 {{ counts.edges }} / 规格 {{ counts.specs }}；
      应用后 {{ props.plan.dry_run.node_count }} 节点、{{ props.plan.dry_run.branch_count }} 个一级分支
    </p>

    <p v-if="props.plan.dry_run.ok" class="changes__ok">干跑通过，可以应用。</p>
    <div v-else class="changes__bad">
      <p>方案不可应用：</p>
      <ul>
        <li v-for="(violation, index) in props.plan.dry_run.violations" :key="index">
          {{ violation }}
        </li>
      </ul>
    </div>
    <ul v-if="props.plan.dry_run.warnings.length" class="changes__warn">
      <li v-for="(warning, index) in props.plan.dry_run.warnings" :key="index">{{ warning }}</li>
    </ul>

    <div class="changes__list">
      <p v-for="(node, index) in props.plan.proposal.add_nodes" :key="`a${index}`" class="changes__item">
        加《{{ node.label }}》挂到《{{ node.parent }}》下（{{
          placement(node.placement, node.reference)
        }}）——{{ node.reason }}
      </p>
      <p v-for="(node, index) in props.plan.proposal.move_nodes" :key="`m${index}`" class="changes__item">
        移动《{{ node.node }}》到《{{ node.parent }}》下（{{
          placement(node.placement, node.reference)
        }}）——{{ node.reason }}
      </p>
      <p v-for="(node, index) in props.plan.proposal.rename_nodes" :key="`r${index}`" class="changes__item">
        《{{ node.node }}》改名《{{ node.label }}》——{{ node.reason }}
      </p>
      <p v-for="(node, index) in props.plan.proposal.retire_nodes" :key="`x${index}`" class="changes__item">
        撤下《{{ node.node }}》——{{ node.reason }}
      </p>
      <p v-for="(edge, index) in props.plan.proposal.add_edges" :key="`e${index}`" class="changes__item">
        加边《{{ edge.pre }}》→《{{ edge.suc }}》（{{ edge.kind }}）——{{ edge.reason }}
      </p>
      <p v-for="(spec, index) in props.plan.proposal.specs" :key="`s${index}`" class="changes__item">
        写规格《{{ spec.node }}》：目标 {{ list(spec.objectives) }}；讲什么
        {{ list(spec.scope_in) }}；不讲 {{ list(spec.scope_out) }}；验收
        {{ list(spec.acceptance) }}<template v-if="spec.length_budget">；篇幅
        {{ spec.length_budget }}</template>——{{ spec.reason }}
      </p>
      <p v-if="changeCount === 0 && props.plan.proposal.notes" class="changes__item">
        没有改动：{{ props.plan.proposal.notes }}
      </p>
    </div>
  </section>
</template>

<style scoped>
.changes {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.changes__summary {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.changes__ok {
  color: var(--ok);
  font-size: var(--fs-sm);
  margin: 0;
}

.changes__bad,
.changes__warn {
  color: var(--warning);
  font-size: var(--fs-sm);
  margin: 0;
}

.changes__bad ul {
  margin: 0;
  padding-left: var(--sp-4);
}

.changes__warn {
  padding-left: var(--sp-4);
}

.changes__list {
  background: var(--bg-raised);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  max-height: 22rem;
  overflow-y: auto;
  padding: var(--sp-2);
}

.changes__item {
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}
</style>
