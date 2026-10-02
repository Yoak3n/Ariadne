/**
 * 纯函数：把回复正文按**已知术语**切成片段（设计 5.7 的内联术语 chip）。
 *
 * 关键设计选择：**不要求模型在正文里打标记**。标记法会让模型多一个可犯的错
 * （漏标、标错、格式漂移），而术语表本来就是权威名单——前端照着名单匹配即可，
 * 稳且零提示词成本。
 *
 * 不碰 Vue、不碰 IPC，所以能直接单测。
 */

import type { TermRow } from "../types";

/** 切分后的片段。 */
export type TermSegment =
  | { kind: "text"; text: string }
  | { kind: "term"; text: string; term: TermRow };

/** 一个候选术语（按名字长度降序，长名优先匹配）。 */
interface Candidate {
  name: string;
  term: TermRow;
}

/** ASCII 字母数字（术语边界判断用；中文逐字匹配不需要）。 */
const ASCII_WORD = /[0-9A-Za-z_]/;

/**
 * 把正文切成「文本 / 术语」片段。
 *
 * 规则：
 * - **最长优先**：`一等函数` 命中时不再匹配 `函数`。
 * - **ASCII 词边界**：`GIL` 不会在 `GILfoo` 里命中（中文不受限）。
 * - **跳过代码段**：反引号包裹的内容（`` `x = 1` ``）不匹配术语，免得代码里的词也变成 chip。
 */
export function splitTerms(text: string, terms: TermRow[]): TermSegment[] {
  const candidates: Candidate[] = terms
    .filter((t) => t.term.trim() !== "")
    .map((t) => ({ name: t.term, term: t }))
    .sort((a, b) => b.name.length - a.name.length);

  const out: TermSegment[] = [];
  if (!candidates.length) {
    return text ? [{ kind: "text", text }] : [];
  }

  let buffer = "";
  let i = 0;
  let inCode = false;
  const flush = (): void => {
    if (buffer) {
      out.push({ kind: "text", text: buffer });
      buffer = "";
    }
  };

  while (i < text.length) {
    if (text[i] === "`") {
      // 代码段边界：整段（含反引号）都当普通文本
      inCode = !inCode;
      buffer += text[i];
      i += 1;
      continue;
    }
    if (inCode) {
      buffer += text[i];
      i += 1;
      continue;
    }

    const hit = candidates.find(
      (c) => text.startsWith(c.name, i) && boundaryOk(text, i, c.name.length),
    );
    if (hit) {
      flush();
      out.push({ kind: "term", text: hit.name, term: hit.term });
      i += hit.name.length;
      continue;
    }
    buffer += text[i];
    i += 1;
  }
  flush();
  return out;
}

/** 词边界：术语两端是 ASCII 字母数字时，相邻字符不能也是 ASCII 字母数字。 */
function boundaryOk(text: string, start: number, length: number): boolean {
  const head = text[start];
  const tail = text[start + length - 1];
  const before = start > 0 ? text[start - 1] : "";
  const after = start + length < text.length ? text[start + length] : "";
  if (ASCII_WORD.test(head) && ASCII_WORD.test(before)) return false;
  if (ASCII_WORD.test(tail) && ASCII_WORD.test(after)) return false;
  return true;
}

/** chip 的 hover 文案：解释（有则给）+ 等级 + 未接触的前置。 */
export function termHint(term: TermRow): string {
  const parts: string[] = [];
  parts.push(term.definition ? `${term.definition}` : term.term);
  parts.push(`认识等级：${term.familiarity}`);
  const unmet = term.prereqs.filter((p) => p.familiarity === "没见过").map((p) => p.term);
  if (unmet.length) {
    parts.push(`前置未接触：${unmet.join("、")}`);
  }
  parts.push("点击开一条支线追问（主线不动）");
  return parts.join(" · ");
}

/** 未接触的前置术语名。 */
export function unmetPrereqs(term: TermRow): string[] {
  return term.prereqs.filter((p) => p.familiarity === "没见过").map((p) => p.term);
}
