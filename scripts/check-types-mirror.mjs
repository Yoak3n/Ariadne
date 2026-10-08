// 前后端类型镜像检查：`src/shared/types.ts` 是 Rust `Serialize` 形状的**手写镜像**
// （AGENTS.md 明写「改 Rust 端字段要同步这里」）。手写镜像必然漂移，这条检查就是那个信号。
//
// 两级判据：
//   1. **字段名**：按名字配对的 interface / struct，字段集合必须双向一致；
//   2. **字段类型**：可归一化的类型必须等价（`String→string`、`Option<T>→T | null`、
//      `Vec<T>→T[]`、整数→`number`、`HashMap<String,V>→Record<string,V>`）。
//      另放行一种写法：Rust `String` ↔ TS 字符串字面量联合（TS 更窄，方向安全）。
//      Rust **无字段枚举** ↔ TS 字面量联合则要求**取值集合相等**（等于在同一处
//      钉住节点种类/状态取值）。归一化不了的组合不算错，列进「未能判定」提示。
//
// 为什么不直接生成：生成式改造要跨 3 个 crate 协调、且 `i64 → bigint` 这类映射要逐字段
// 决定语义（改错会静默改变 IPC 契约）。字段名 + 类型两级比对能以零风险挡住绝大多数漂移。
//
// 名字不同的镜像（`MissingItem → CheckMissing` 等）在 `ALIASES` 里显式登记。
//
// 已知不能检查的：定义在**别的仓库**的（如 `BranchNode` 来自 cos 的 `cos-session`）、
// 前端独有的形状（`DocBlock` / `NodeAction` / `CardAction` / `ChatMessage`）——
// 它们会以「未配对」提示列出，不阻塞。
//
// 用法：node scripts/check-types-mirror.mjs [仓库根]   （退出码 0 = 一致）

import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const ROOT = resolve(process.argv[2] ?? ".");
const TS_FILE = join(ROOT, "src/shared/types.ts");
const RUST_DIRS = ["crates", "src-tauri/src"];

/** 名字不同的镜像：Rust 名 → TS 名。 */
const ALIASES = { MissingItem: "CheckMissing", WrongItem: "CheckWrong" };

const problems = [];
const undecided = [];

/** 递归收集 .rs。 */
function rustFiles(dir, out = []) {
  const full = join(ROOT, dir);
  if (!existsSync(full)) return out;
  for (const name of readdirSync(full)) {
    const path = join(full, name);
    if (statSync(path).isDirectory()) rustFiles(relative(ROOT, path), out);
    else if (name.endsWith(".rs")) out.push(relative(ROOT, path).split("\\").join("/"));
  }
  return out;
}

// —— 类型归一化 ——

/** Rust 类型 → 规范形。 */
function rustType(raw) {
  const s = raw.trim();
  let m;
  if ((m = s.match(/^Option<(.+)>$/))) return { k: "opt", of: rustType(m[1]) };
  if ((m = s.match(/^Vec<(.+)>$/))) return { k: "arr", of: rustType(m[1]) };
  if ((m = s.match(/^HashMap<\s*String\s*,\s*(.+)>$/))) return { k: "map", of: rustType(m[1]) };
  if (/^(String|&str|&'static str)$/.test(s)) return { k: "string" };
  if (s === "bool") return { k: "bool" };
  if (/^(i8|i16|i32|i64|u8|u16|u32|u64|usize|isize|f32|f64)$/.test(s)) return { k: "num" };
  if (s === "serde_json::Value") return { k: "any" };
  if (/^[A-Z]\w*$/.test(s)) return { k: "named", name: ALIASES[s] ?? s };
  return { k: "unknown", raw: s };
}

/** TS 类型 → 规范形。 */
function tsType(raw) {
  let s = raw.trim().replace(/\s+/g, " ");
  if (s.startsWith("(") && s.endsWith(")")) s = s.slice(1, -1).trim();
  // 单个字面量（`kind: "branch"`）与字面量联合同处理，否则会落到「未能判定」而漏检
  if (/^"[^"]*"$/.test(s)) return { k: "strings", values: [s.slice(1, -1)] };
  const parts = s.split(" | ");
  if (parts.length > 1) {
    // 全字符串字面量联合（TS 侧更窄）：`"branch" | "turn"`。Rust 那边可能是
    // 无字段枚举，也可能是 String——两者都安全（消费者看到的是子集）。
    if (parts.every((p) => /^"[^"]*"$/.test(p))) {
      return { k: "strings", values: parts.map((p) => p.slice(1, -1)) };
    }
    const nonNull = parts.filter((p) => p !== "null" && p !== "undefined");
    const hasNull = parts.some((p) => p === "null" || p === "undefined");
    if (nonNull.length === 1) {
      const inner = tsType(nonNull[0]);
      return hasNull ? { k: "opt", of: inner } : inner;
    }
    return { k: "union", of: parts.map(tsType) };
  }
  let m;
  if ((m = s.match(/^(.+)\[\]$/))) return { k: "arr", of: tsType(m[1]) };
  if ((m = s.match(/^Record<string, (.+)>$/))) return { k: "map", of: tsType(m[1]) };
  if (s === "string") return { k: "string" };
  if (s === "boolean") return { k: "bool" };
  if (s === "number") return { k: "num" };
  if (s === "unknown" || s === "any") return { k: "any" };
  if (/^[A-Z]\w*$/.test(s)) return { k: "named", name: s };
  return { k: "unknown", raw: s };
}

const norm = (t) => JSON.stringify(t);

/** PascalCase → snake_case（只为 `#[serde(rename_all = "snake_case")]` 用）。 */
function snake(name) {
  return name.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase();
}

/** 两级判定：先严格相等；再放行「TS 更窄」的两种情况（安全方向）。 */
function compatible(rs, ts) {
  if (norm(rs) === norm(ts)) return true;
  // Rust 无字段枚举（序列化成字符串）↔ TS 字符串字面量联合：**取值集合必须相等**
  // （TS 少一个变体 = 前端没处理那种节点；多一个 = 前端在等一个不存在的取值）
  if (rs.k === "named" && ts.k === "strings") {
    const expected = rustEnums.get(rs.name);
    if (!expected) return false;
    return (
      expected.size === ts.values.length && ts.values.every((v) => expected.has(v))
    );
  }
  // Rust String ↔ TS 字符串字面量联合
  if (rs.k === "string" && ts.k === "strings") return true;
  if (rs.k === "opt" && ts.k === "opt") return compatible(rs.of, ts.of);
  if (rs.k === "arr" && ts.k === "arr") return compatible(rs.of, ts.of);
  if (rs.k === "map" && ts.k === "map") return compatible(rs.of, ts.of);
  return false;
}
const hasUnknown = (t) =>
  t.k === "unknown" ||
  (t.of !== undefined && (Array.isArray(t.of) ? t.of.some(hasUnknown) : hasUnknown(t.of)));

// —— TS 侧 ——
const ts = readFileSync(TS_FILE, "utf8");
const tsInterfaces = new Map();
for (const m of ts.matchAll(/export interface (\w+)\s*\{([\s\S]*?)\n\}/g)) {
  const fields = new Map();
  for (const f of m[2].matchAll(/^ {2}(\w+)\??: ([^;]+);/gm)) fields.set(f[1], f[2].trim());
  tsInterfaces.set(m[1], fields);
}

// —— Rust 侧 ——
const rustStructs = new Map();
/** 无字段枚举名 → 序列化后的取值集合（与 TS 的字面量联合逐个比对）。 */
const rustEnums = new Map();
for (const file of RUST_DIRS.flatMap((d) => rustFiles(d))) {
  const text = readFileSync(join(ROOT, file), "utf8");
  for (const m of text.matchAll(/(#\[serde\(([^)]*)\)\]\s*)?pub enum (\w+)\s*\{([\s\S]*?)\n\}/g)) {
    const [, , attrs = "", name, body] = m;
    const style = /rename_all\s*=\s*"([^"]+)"/.exec(attrs)?.[1] ?? null;
    const values = new Set();
    for (const line of body.split("\n")) {
      const v = /^ {4}(\w+)\s*[,{(]?\s*$/.exec(line.trimEnd());
      if (!v) continue;
      values.add(style === "snake_case" ? snake(v[1]) : v[1]);
    }
    // 带字段的变体（如 `Aborted { cause }`）也会被收进来，但它们不是「取值集合」的
    // 好样本；只在整段都是无字段变体时才登记。
    if (values.size && !/[{(]/.test(body.replace(/^\s*\/\/.*$/gm, ""))) rustEnums.set(name, values);
  }
  for (const m of text.matchAll(/pub struct (\w+)\s*\{([\s\S]*?)\n\}/g)) {
    const fields = new Map();
    for (const line of m[2].split("\n")) {
      // `#[serde(skip)]` 的字段不上线，不该要求镜像里有
      if (/^\s*#\[serde\([^)]*skip/.test(line)) continue;
      const f = line.match(/^\s+pub (\w+): (.+),$/);
      if (f) fields.set(f[1], f[2]);
    }
    if (!rustStructs.has(m[1])) rustStructs.set(m[1], { fields, file });
  }
}

// —— 比对 ——
let paired = 0;
const unmatched = [];
for (const [tsName, tsFields] of [...tsInterfaces].sort()) {
  const rustName = Object.keys(ALIASES).find((r) => ALIASES[r] === tsName) ?? tsName;
  const rust = rustStructs.get(rustName);
  if (!rust) {
    unmatched.push(tsName);
    continue;
  }
  paired += 1;

  for (const [f, tsRaw] of tsFields) {
    if (!rust.fields.has(f)) {
      problems.push(`${tsName}.${f}：TS 声明了，Rust（${rust.file}）没有`);
      continue;
    }
    const rsRaw = rust.fields.get(f);
    const rsT = rustType(rsRaw);
    const tsT = tsType(tsRaw);
    if (hasUnknown(rsT) || hasUnknown(tsT)) {
      undecided.push(`${tsName}.${f}：rs \`${rsRaw}\` / ts \`${tsRaw}\`（归一化不了，靠人眼）`);
      continue;
    }
    if (!compatible(rsT, tsT)) {
      problems.push(
        `${tsName}.${f}：类型不一致——Rust（${rust.file}）\`${rsRaw}\` vs TS \`${tsRaw}\``,
      );
    }
  }
  for (const f of rust.fields.keys()) {
    if (!tsFields.has(f)) {
      problems.push(`${tsName}.${f}：Rust（${rust.file}）有，TS 少了——改 Rust 字段要同步 types.ts`);
    }
  }
}

if (problems.length) {
  console.error("✗ 前后端类型镜像不一致：\n");
  for (const p of problems) console.error("  " + p);
  console.error(
    `\n共 ${problems.length} 条。src/shared/types.ts 是手写镜像，规则见 AGENTS.md「前端」一节。`,
  );
  process.exit(1);
}

console.log(`✓ 前后端类型镜像一致（配对 ${paired} 个 interface / struct，含字段类型）`);
if (undecided.length) {
  console.log(`提示：${undecided.length} 个字段的类型归一化不了（不阻塞）：`);
  for (const u of undecided) console.log("  · " + u);
}
if (unmatched.length) {
  console.log(
    `提示：${unmatched.length} 个 interface 没有对应 Rust struct（前端独有或定义在别的仓库）：`,
  );
  console.log("  " + unmatched.join("、"));
}
