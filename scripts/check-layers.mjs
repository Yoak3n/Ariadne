// 前端分层检查：把 AGENTS.md 的目录约定变成一条可执行的规则。
//
// 为什么要有这个脚本：分层规则写在文档里，但没人会在改代码时逐个核对 import。
// 目录一旦被人"顺手"引用回去，层就慢慢糊了——而糊掉之后没有任何信号。
// 这条检查零依赖、只看相对导入，几十毫秒跑完，适合放进提交前的手工清单。
//
// 规则（`src/` 下的四层 + 侧车）：
//   root            App.vue / main.ts —— 组合根，可以引任何人
//   app             外壳与装配       —— 只能引 features / shared
//   features/<名>   功能纵切         —— 只能引 shared（**不许引别的 feature，也不许引 app**）
//   shared          跨功能内核       —— 叶子，不许引上面任何一层
//   dev             开发工具         —— 只能引 features / shared，且**不许被业务引用**
//
// 三种静默失效要防住（都是本脚本自己会漏的地方）：
//   1. 单引号 import —— 老正则只认双引号，写 `from './x'` 会被整条放行；
//   2. 路径别名     —— 只解析相对导入，一旦引入 `@/`、`~/` 别名，检查会整体失效，
//                      所以这里把别名直接判为违规并提示先更新本脚本（而不是假装通过）；
//   3. 注释里的假 import —— 正则无法区分代码与注释，属于已知误报来源（保守方向是误报，不是漏报）。
//
// 用法：node scripts/check-layers.mjs [仓库根]   （退出码 0 = 合规）

import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { dirname, join, normalize, relative, resolve } from "node:path";

const ROOT = resolve(process.argv[2] ?? ".");
const SRC = join(ROOT, "src");

/** 递归收集 src 下的 .vue / .ts。 */
function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, out);
    else if (/\.(vue|ts)$/.test(name)) out.push(full);
  }
  return out;
}

/** 文件 → 层名。`features/x` 这一层单独成组，便于查跨功能引用。 */
function layerOf(rel) {
  if (rel.startsWith("src/app/")) return "app";
  if (rel.startsWith("src/features/")) return `features/${rel.split("/")[2]}`;
  if (rel.startsWith("src/shared/")) return "shared";
  if (rel.startsWith("src/dev/")) return "dev";
  return "root";
}

// 单引号与双引号都认（见文件头第 1 条）。
const IMPORT = /(?:from\s+|import\(\s*|^import\s+)["']([^"']+)["']/gm;
const ALIAS = /^[@~]\//;

/** from → to → 出现该依赖的文件（用于报错时给出样本）。 */
const deps = new Map();
const aliases = new Map();

for (const file of walk(SRC)) {
  const rel = relative(ROOT, file).split("\\").join("/");
  const text = readFileSync(file, "utf8");
  for (const m of text.matchAll(IMPORT)) {
    const spec = m[1];
    if (ALIAS.test(spec)) {
      if (!aliases.has(spec)) aliases.set(spec, []);
      aliases.get(spec).push(rel);
      continue;
    }
    if (!spec.startsWith(".")) continue; // 裸包名（vue / naive-ui…）不参与分层
    const lex = normalize(join(dirname(rel), spec)).split("\\").join("/");
    // 相对导入可以省扩展名；逐个试一遍，命中即算这个依赖
    const hit = [lex, `${lex}.ts`, `${lex}.vue`, `${lex}.css`, `${lex}/index.ts`].find((c) =>
      existsSync(join(ROOT, c)),
    );
    if (!hit) continue;
    const from = layerOf(rel);
    const to = layerOf(hit);
    if (from === to) continue;
    if (!deps.has(from)) deps.set(from, new Map());
    const targets = deps.get(from);
    if (!targets.has(to)) targets.set(to, new Set());
    targets.get(to).add(rel);
  }
}

const problems = [];
for (const [from, targets] of [...deps].sort()) {
  for (const [to, files] of [...targets].sort()) {
    const sample = [...files].sort().slice(0, 3).join("、");
    const where = `（${sample}${files.size > 3 ? " 等" : ""}）`;
    if (from === "shared") {
      problems.push(`shared → ${to}：shared 是叶子，不许依赖上层 ${where}`);
    }
    if (from.startsWith("features/")) {
      if (to === "app") problems.push(`${from} → app：功能不许依赖 app ${where}`);
      if (to.startsWith("features/")) {
        problems.push(`${from} → ${to}：功能之间不许互相依赖（该上移到 shared）${where}`);
      }
      if (to === "dev") problems.push(`${from} → dev：业务不许依赖开发工具 ${where}`);
    }
    if (from === "app" && to === "dev") {
      problems.push(`app → dev：外壳不许依赖开发工具 ${where}`);
    }
    if (from === "dev" && (to === "app" || to === "root")) {
      problems.push(`dev → ${to}：开发工具不许依赖 app / 组合根 ${where}`);
    }
  }
}

for (const [spec, files] of [...aliases].sort()) {
  const sample = [...new Set(files)].sort().slice(0, 3).join("、");
  problems.push(
    `发现别名导入 "${spec}"（${sample}）：本脚本只解析相对导入，` +
      `引入别名前请先更新 scripts/check-layers.mjs，否则分层检查会静默失效`,
  );
}

if (problems.length) {
  console.error("✗ 前端分层检查未通过：\n");
  for (const p of problems) console.error("  " + p);
  console.error(`\n共 ${problems.length} 条。规则见 AGENTS.md「前端」一节。`);
  process.exit(1);
}
console.log("✓ 前端分层检查通过");
