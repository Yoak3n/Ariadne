/**
 * 正文 markdown 渲染 + 术语 chip 的 inline 装饰。
 *
 * 为什么是「渲染后再处理 HTML」而不是组件式渲染：正文走 markdown → HTML 字符串，
 * chip 必须能出现在 `<li>` / `<strong>` / 段落里（设计 5.10：chip 是**排版公民**，
 * 是 inline 元素不是画布图形），而 v-html 里插不进 Vue 组件。
 * 所以：markdown 渲染 → DOM 走一遍把术语包成 `<button data-term>` → 容器上做事件委托。
 *
 * 成本可控的关键：**装饰只发生在挂载的块上**（虚拟化只挂视口内那几块），
 * 且装饰结果按块 id 缓存，来回滚动不重复解析。
 */

import MarkdownIt from "markdown-it";

import { splitTerms, termHint } from "./terms";
import type { TermRow } from "../types";

/**
 * 唯一的 markdown 实例。
 *
 * `html: false` 是**安全边界**：正文来自模型，禁掉 raw HTML 才不会被注进任意标签。
 * `linkify: false` 同理（不自动把裸链接变成可点元素）。
 */
const md = new MarkdownIt({
  html: false,
  linkify: false,
  breaks: false,
  typographer: false,
});

/** markdown 源 → HTML。 */
export function renderMarkdown(text: string): string {
  return md.render(text);
}

/** chip 的 class（样式与事件委托都认它）。 */
export const CHIP_CLASS = "term-chip";

/** 术语 chip 的数据属性名（点击时从这里取术语名）。 */
export const CHIP_DATA = "data-term";

/** 装饰时跳过的标签（代码里的词不该变成 chip）。 */
const SKIP_TAGS = new Set(["CODE", "PRE", "A"]);

/**
 * 把 HTML 里的**已知术语**包成 chip；没命中术语时原样返回（省一次序列化）。
 *
 * `terms` 为空直接短路——无术语的领域不该付这份解析成本。
 */
export function decorateTerms(html: string, terms: TermRow[]): string {
  if (!terms.length || !html) return html;
  const host = document.createElement("div");
  host.innerHTML = html;

  const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) => {
      // 跳过代码段与链接内的文本
      for (let el = node.parentElement; el && el !== host; el = el.parentElement) {
        if (SKIP_TAGS.has(el.tagName)) return NodeFilter.FILTER_REJECT;
      }
      return NodeFilter.FILTER_ACCEPT;
    },
  });

  const targets: Text[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    targets.push(n as Text);
  }

  let decorated = 0;
  for (const textNode of targets) {
    const segments = splitTerms(textNode.data, terms);
    if (!segments.some((s) => s.kind === "term")) continue;
    decorated += 1;
    const frag = document.createDocumentFragment();
    for (const seg of segments) {
      if (seg.kind === "text") {
        frag.appendChild(document.createTextNode(seg.text));
        continue;
      }
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = CHIP_CLASS;
      chip.setAttribute(CHIP_DATA, seg.term.term);
      chip.title = termHint(seg.term);
      if (seg.term.familiarity === "没见过") chip.classList.add("term-chip--unmet");
      chip.textContent = seg.text;
      frag.appendChild(chip);
    }
    textNode.parentNode?.replaceChild(frag, textNode);
  }
  return decorated ? host.innerHTML : html;
}
