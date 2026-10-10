// Rust 侧结构检查：把 AGENTS.md 的硬约定变成可执行的断言。
//
// 前端有 check-layers.mjs 兜底，Rust 侧此前只有文档——「mod.rs 只做声明」
// 「文件 300/500 行」「依赖方向单向」「crates/* 不得依赖 Tauri」全靠人记。
// 这条脚本零依赖、只做文本断言，几十毫秒跑完，与 check-layers.mjs 对称。
//
// 判据分两层：
//   * 错误（退出码 1）：构建期依赖方向、crate 之间的反向引用、文件超硬限；
//   * 提示（不阻塞）   ：软限超标、mod.rs 偏大、已知偏差清单——让漂移可见，但不挡提交。
//
// 为什么用文本断言而不是 cargo 元数据：本脚本要能在没装 cargo 的环境跑，
// 且要能检查「模块级」方向（graph/ 不许摸 rusqlite），而 Cargo.toml 只到 crate 级。
//
// 用法：node scripts/check-rust-layers.mjs [仓库根]

import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const ROOT = resolve(process.argv[2] ?? ".");
const HARD_LIMIT = 500; // 文件硬限（AGENTS.md）
const SOFT_LIMIT = 300; // 文件软限
const MOD_RS_NOTICE = 90; // mod.rs 超过就提示（只做声明与 re-export 时不会这么长）

const errors = [];
const notices = [];

/** 递归收集目录下的文件。 */
function walkFiles(dir, filter, out = []) {
  if (!existsSync(dir)) return out;
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walkFiles(full, filter, out);
    else if (filter(name)) out.push(full);
  }
  return out;
}

const rel = (full) => relative(ROOT, full).split("\\").join("/");
const read = (full) => readFileSync(full, "utf8");
/** 去掉行注释后再断言，避免「注释里提到 tauri」这类误报。 */
const stripComments = (text) =>
  text
    .split("\n")
    .map((l) => l.split("//")[0])
    .join("\n");

const rsFiles = (dir) => walkFiles(join(ROOT, dir), (n) => n.endsWith(".rs"));

// —— 1. crate 依赖方向（读 manifest，比源码更硬） ——
for (const crate of ["ariadne-agent", "ariadne-pipeline", "ariadne-cli"]) {
  const manifest = join(ROOT, "crates", crate, "Cargo.toml");
  if (!existsSync(manifest)) {
    errors.push(`crates/${crate}/Cargo.toml 不存在（重命名了？请同步本脚本）`);
    continue;
  }
  const text = read(manifest);
  if (/^\s*tauri(-[a-z]+)?\s*=/m.test(text)) {
    errors.push(`crates/${crate}/Cargo.toml 依赖了 tauri：crates/* 不得依赖 Tauri`);
  }
}
const agentManifest = join(ROOT, "crates/ariadne-agent/Cargo.toml");
if (existsSync(agentManifest) && /ariadne-pipeline/.test(read(agentManifest))) {
  errors.push(
    "crates/ariadne-agent/Cargo.toml 依赖了 ariadne-pipeline：能力层 → 领域层是反向依赖",
  );
}

// —— 2. 源码级反向引用 / 模块边界 ——
/** mustNotContain: [描述, 目录, 正则] */
const sourceRules = [
  [
    "能力层引用了领域层",
    "crates/ariadne-agent/src",
    /\bariadne_pipeline\b/,
  ],
  [
    "graph/ 摸了数据库（图谱契约必须零 IO）",
    "crates/ariadne-pipeline/src/graph",
    /\brusqlite\b|\bcrate::db\b/,
  ],
  [
    "config/ 反向依赖了上层（config 是叶子）",
    "src-tauri/src/config",
    /\bcrate::(app|shell|core|commands)\b/,
  ],
  [
    "core/ 反向依赖了 app / shell / commands",
    "src-tauri/src/core",
    /\bcrate::(app|shell|commands)\b/,
  ],
];
for (const [what, dir, pattern] of sourceRules) {
  for (const file of rsFiles(dir)) {
    const text = stripComments(read(file));
    if (pattern.test(text)) errors.push(`${rel(file)}：${what}`);
  }
}

// —— 3. 已知偏差：只提示、不阻塞（AGENTS.md「已知偏差」一节） ——
for (const file of rsFiles("src-tauri/src/shell")) {
  if (/Handle::global\(\)|crate::app::/.test(stripComments(read(file)))) {
    notices.push(`${rel(file)}：仍经 app::handle 取 AppHandle（AGENTS.md 已知偏差）`);
  }
}

// —— 4. 文件长度：硬限报错，软限提示 ——
const hard = [];
const soft = [];
const bigMods = [];
for (const dir of ["crates", "src-tauri/src"]) {
  for (const file of rsFiles(dir)) {
    const lines = read(file).split("\n").length;
    if (lines > HARD_LIMIT) hard.push(`${rel(file)} ${lines} 行`);
    else if (lines > SOFT_LIMIT) soft.push(`${rel(file)} ${lines} 行`);
    if (file.endsWith("mod.rs") && lines > MOD_RS_NOTICE) {
      bigMods.push(`${rel(file)} ${lines} 行`);
    }
  }
}
for (const item of hard) errors.push(`${item}：超 ${HARD_LIMIT} 行硬限，按职责拆文件`);

// —— 输出 ——
if (notices.length) {
  console.log(`提示（${notices.length} 条，不阻塞）：`);
  for (const n of notices) console.log("  · " + n);
  console.log("");
}
if (soft.length) {
  console.log(`提示：${soft.length} 个文件超过 ${SOFT_LIMIT} 行软限（不阻塞，按职责拆）：`);
  for (const s of soft) console.log("  · " + s);
  console.log("");
}
if (bigMods.length) {
  console.log(
    `提示：${bigMods.length} 个 mod.rs 超过 ${MOD_RS_NOTICE} 行——AGENTS.md 要求它只做声明与 re-export：`,
  );
  for (const m of bigMods) console.log("  · " + m);
  console.log("");
}
if (errors.length) {
  console.error("✗ Rust 结构检查未通过：\n");
  for (const e of errors) console.error("  " + e);
  console.error(`\n共 ${errors.length} 条。规则见 AGENTS.md「硬性规范」一节。`);
  process.exit(1);
}
console.log("✓ Rust 结构检查通过");
