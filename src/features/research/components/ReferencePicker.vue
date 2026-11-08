<script setup lang="ts">
/**
 * 参考资料输入：本地文件 / 网址 / 粘贴长文本。
 *
 * 只收集用户的选择，不做抽取（PDF / 网页 / OCR 都在后端生成前完成）。
 * 文件选择用 Tauri 原生对话框；这里不碰 IPC 细节，只把 `ReferenceInput[]`
 * 交给调用方（建课入口与生成课程面板共用）。
 */

import { open } from "@tauri-apps/plugin-dialog";
import { NButton, NInput, NSelect, NTag } from "naive-ui";
import { computed, ref } from "vue";

import {
  appendReference,
  looksLikeUrl,
  MAX_TEXT_INPUT_CHARS,
  pickedPaths,
  referenceKey,
  referenceKindLabel,
  referenceLabel,
  type ReferenceInput,
} from "../lib/references";

const props = withDefaults(
  defineProps<{
    modelValue: ReferenceInput[];
    disabled?: boolean;
  }>(),
  { disabled: false },
);
const emit = defineEmits<{ "update:modelValue": [references: ReferenceInput[]] }>();

const showText = ref(false);
const urlDraft = ref("");
const textDraft = ref("");
const error = ref<string | null>(null);

/** 当前主教材（按 kind+value 匹配；不靠下标——删一条不会错位）。 */
const primaryKey = computed(() => {
  const found = props.modelValue.find((reference) => reference.primary);
  return found ? referenceKey(found) : "";
});

const primaryOptions = computed(() => [
  { label: "不指定（按主题建图）", value: "" },
  ...props.modelValue.map((reference) => ({
    label: referenceLabel(reference),
    value: referenceKey(reference),
  })),
]);

function setPrimary(value: string | null): void {
  if (props.disabled) return;
  const key = value ?? "";
  emit(
    "update:modelValue",
    props.modelValue.map((reference) => ({
      ...reference,
      primary: key !== "" && referenceKey(reference) === key,
    })),
  );
}

/** 文件选择框：支持文本、文档、图片、视频；实际能读到什么由后端判定。 */
const FILTERS = [
  {
    name: "参考资料",
    extensions: [
      "pdf",
      "md",
      "markdown",
      "txt",
      "html",
      "htm",
      "docx",
      "pptx",
      "epub",
      "png",
      "jpg",
      "jpeg",
      "webp",
      "gif",
      "mp4",
      "mov",
      "mkv",
      "webm",
    ],
  },
];

async function pickFiles(): Promise<void> {
  if (props.disabled) return;
  error.value = null;
  try {
    const picked = await open({
      multiple: true,
      directory: false,
      filters: FILTERS,
    });
    let next = props.modelValue;
    for (const path of pickedPaths(picked)) {
      next = appendReference(next, { kind: "file", value: path });
    }
    if (next !== props.modelValue) emit("update:modelValue", next);
  } catch (cause) {
    error.value = `打开文件选择框失败：${String(cause)}`;
  }
}

function addUrl(): void {
  if (props.disabled) return;
  // 允许一次贴多条：空格 / 换行分隔；任何一条不合法就整批不加入，避免半截成功。
  const values = urlDraft.value
    .split(/\s+/)
    .map((value) => value.trim())
    .filter(Boolean);
  if (values.length === 0) return;
  const invalid = values.find((value) => !looksLikeUrl(value));
  if (invalid) {
    error.value = `网址要以 http:// 或 https:// 开头：${invalid}`;
    return;
  }
  error.value = null;
  let next = props.modelValue;
  for (const value of values) {
    next = appendReference(next, { kind: "url", value });
  }
  emit("update:modelValue", next);
  urlDraft.value = "";
}

function addText(): void {
  if (props.disabled) return;
  const value = textDraft.value.trim();
  if (!value) return;
  if (value.length > MAX_TEXT_INPUT_CHARS) {
    error.value = `粘贴的文本太长（${value.length} 字，上限 ${MAX_TEXT_INPUT_CHARS} 字），请分成几段`;
    return;
  }
  error.value = null;
  emit("update:modelValue", appendReference(props.modelValue, { kind: "text", value }));
  textDraft.value = "";
  showText.value = false;
}

function remove(index: number): void {
  if (props.disabled) return;
  const next = [...props.modelValue];
  next.splice(index, 1);
  emit("update:modelValue", next);
}

function clearAll(): void {
  if (props.disabled) return;
  emit("update:modelValue", []);
}
</script>

<template>
  <div class="refs">
    <div class="refs__head">
      <span class="refs__title">参考资料（可选）</span>
      <span class="refs__hint">
        课程会先读这些材料，用它们判断你想学的范围与重点，再搭结构。
      </span>
      <span v-if="modelValue.length" class="refs__selected">
        已选 {{ modelValue.length }} 份
      </span>
    </div>

    <div class="refs__actions">
      <NButton size="small" secondary :disabled="disabled" @click="pickFiles">
        选择文件
      </NButton>
      <NButton size="small" quaternary :disabled="disabled" @click="showText = !showText">
        {{ showText ? "收起文本" : "粘贴长文本" }}
      </NButton>
      <span class="refs__formats">
        文件可一次多选；文件、网址、文本可以混着加（PDF / Word / PPT / EPUB / Markdown / 图片 / 视频）
      </span>
    </div>

    <div class="refs__url">
      <NInput
        v-model:value="urlDraft"
        type="textarea"
        :autosize="{ minRows: 1, maxRows: 3 }"
        size="small"
        placeholder="粘贴网址（一行一个，可一次多个；网页 / 在线视频）"
        :disabled="disabled"
      />
      <NButton size="small" :disabled="disabled || !urlDraft.trim()" @click="addUrl">
        加入
      </NButton>
    </div>

    <div v-if="showText" class="refs__text">
      <NInput
        v-model:value="textDraft"
        type="textarea"
        :rows="4"
        placeholder="把讲义、笔记、大纲或书里的长段文字直接粘贴到这里"
        :disabled="disabled"
      />
      <div class="refs__text-actions">
        <span class="refs__count">{{ textDraft.length }} 字</span>
        <NButton
          size="small"
          :disabled="disabled || !textDraft.trim()"
          @click="addText"
        >
          加入这段文字
        </NButton>
      </div>
    </div>

    <div v-if="modelValue.length" class="refs__list">
      <NTag
        v-for="(reference, index) in modelValue"
        :key="`${reference.kind}-${index}`"
        size="small"
        closable
        :disabled="disabled"
        @close="remove(index)"
      >
        <span class="refs__kind">{{ referenceKindLabel(reference) }}</span>
        <span class="refs__label" :title="reference.value">{{ referenceLabel(reference) }}</span>
      </NTag>
      <NButton
        size="tiny"
        quaternary
        :disabled="disabled"
        @click="clearAll"
      >
        清空
      </NButton>
    </div>

    <div v-if="modelValue.length" class="refs__primary">
      <span class="refs__primary-label">主教材</span>
      <NSelect
        :value="primaryKey"
        :options="primaryOptions"
        size="small"
        :disabled="disabled"
        @update:value="setPrimary"
      />
      <span class="refs__formats">
        有主教材时按它的章序建图；没有就按知识主题切。
      </span>
    </div>

    <p v-if="error" class="refs__error">{{ error }}</p>
    <p class="refs__note">
      图片会尝试 OCR、在线视频会尝试字幕；读不到的资料会明确标出来，不会假装看过。
    </p>
  </div>
</template>

<style scoped>
.refs {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.refs__head {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-2);
}
.refs__title {
  font-size: var(--fs-md);
  font-weight: 600;
}
.refs__hint {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
}
.refs__selected {
  color: var(--accent);
  font-size: var(--fs-sm);
  font-weight: 600;
}
.refs__actions {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.refs__formats {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
.refs__url {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-2);
}
.refs__text {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.refs__text-actions {
  align-items: center;
  display: flex;
  justify-content: space-between;
}
.refs__count {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
.refs__list {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.refs__kind {
  color: var(--fg-faint);
  margin-right: var(--sp-1);
}
.refs__label {
  max-width: 18rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.refs__primary {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-2);
}
.refs__primary-label {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
}
.refs__primary :deep(.n-select) {
  min-width: 16rem;
}
.refs__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
}
.refs__note {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  margin: 0;
}
</style>
