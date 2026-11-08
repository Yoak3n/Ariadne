/**
 * 参考资料的前端形状与纯函数（与后端 `research::ReferenceInput` 对齐）。
 *
 * 后端只反序列化（不序列化回来），所以不在 `shared/types.ts` 的镜像检查范围内；
 * 这里保留一份前端类型，避免组件里散落字符串字面量。
 */

export type ReferenceKind = "file" | "url" | "text";

export interface ReferenceInput {
  kind: ReferenceKind;
  value: string;
  title?: string;
  /** 主教材标记（最多一份；有它时线① 按它的章序建图）。 */
  primary?: boolean;
}

/** 一条资料的稳定键（主教材单选靠它匹配，不靠下标）。 */
export function referenceKey(reference: ReferenceInput): string {
  return `${reference.kind}\u0000${reference.value}`;
}

/** 文件路径 → 文件名（用于 chip 显示）。 */
export function fileBasename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** 一条资料的显示名。 */
export function referenceLabel(reference: ReferenceInput): string {
  if (reference.kind === "file") return fileBasename(reference.value);
  if (reference.kind === "url") return reference.value;
  const firstLine = reference.value.split(/\r?\n/).find((line) => line.trim()) ?? "";
  return firstLine.trim().replace(/^#+\s*/, "") || "粘贴的文本";
}

/** 这类资料是否可读（图片 / 视频由后端再判定；这里只做前端提示）。 */
export function referenceKindLabel(reference: ReferenceInput): string {
  return reference.kind === "file" ? "文件" : reference.kind === "url" ? "网址" : "文本";
}

/** 追加并去重（同类型同内容只留一条）。 */
export function appendReference(
  list: ReferenceInput[],
  next: ReferenceInput,
): ReferenceInput[] {
  const exists = list.some(
    (item) => item.kind === next.kind && item.value === next.value,
  );
  return exists ? list : [...list, next];
}

/** 文件选择框可能返回单个字符串、字符串数组或 null。 */
export function pickedPaths(picked: string | string[] | null): string[] {
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

/** 网址是否像 http(s) 地址。 */
export function looksLikeUrl(value: string): boolean {
  return /^https?:\/\//i.test(value.trim());
}

/** 长文本长度上限（与后端 `MAX_REFERENCE_CHARS` 不一致也安全：后端会截断）。 */
export const MAX_TEXT_INPUT_CHARS = 500_000;
