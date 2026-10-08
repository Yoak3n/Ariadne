// 前后端类型镜像检查：`src/shared/types.ts` 是 Rust `Serialize` 形状的**手写镜像**
// （AGENTS.md 明写「改 Rust 端字段要同步这里」）。手写镜像必然漂移，这条检查就是那个信号。
//
// 判据只有一条：**按名字配对的 interface / struct，字段集合必须一致**（双向）。
// 它不检查字段类型与可选性——类型层面的漂移要靠生成（见 docs/code-organization.md 的 B3）。
//
// 为什么值得有：本脚本上线当天就抓到两处真实漂移（`ChatTurn.session_warning`、
// `Snapshot.current_node_id`：Rust 加了字段，TS 从没跟上，前端也因此读不到）。
//
// 已知不能检查的：
//   * 类型定义在**别的仓库**的（如 `BranchNode` 来自 cos 的 `cos-session`）；
//   * 前端独有的形状（`DocBlock` / `NodeAction` / `CardAction` / `ChatMessage` 等）；
//   * `CheckMissing` / `CheckWrong`：名字与能力层的 `MissingItem` / `WrongItem` 不同，
//     按名字配不上，靠人眼。
// 这些会以「未配对」提示列出，不阻塞——但**新增一个镜像类型时请让它配对**。
//
// 用法：node scripts/check-types-mirror.mjs [仓库根]   （退出码 0 = 一致）

import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const ROOT = resolve(process.argv[2] ?? ".");
const TS_FILE = join(ROOT, "src/shared/types.ts");
const RUST_DIRS = ["crates", "src-tauri/src"];

const problems = [];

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

// —— TS 侧：export interface X { ... } 的字段名 ——
const ts = readFileSync(TS_FILE, "utf8");
const tsInterfaces = new Map();
for (const m of ts.matchAll(/export interface (\w+)\s*\{([\s\S]*?)\n\}/g)) {
  const [, name, body] = m;
  // 顶层字段形如 `  field: T;` / `  field?: T;`（不匹配缩进更深的嵌套对象）
  const fields = [...body.matchAll(/^ {2}(\w+)\??:/gm)].map((x) => x[1]);
  tsInterfaces.set(name, fields);
}

// —— Rust 侧：pub struct X { pub field: T } ——
const rustStructs = new Map();
for (const file of RUST_DIRS.flatMap((d) => rustFiles(d))) {
  const text = readFileSync(join(ROOT, file), "utf8");
  for (const m of text.matchAll(/pub struct (\w+)\s*\{([\s\S]*?)\n\}/g)) {
    const [, name, body] = m;
    const fields = [];
    for (const line of body.split("\n")) {
      // `#[serde(skip)]` 的字段不上线，不该要求镜像里有
      if (/^\s*#\[serde\([^)]*skip/.test(line)) continue;
      const f = line.match(/^\s+pub (\w+):/);
      if (f) fields.push(f[1]);
    }
    if (!rustStructs.has(name)) rustStructs.set(name, { fields, file });
  }
}

// —— 双向比对 ——
let paired = 0;
const unmatched = [];
for (const [name, tsFields] of [...tsInterfaces].sort()) {
  const rust = rustStructs.get(name);
  if (!rust) {
    unmatched.push(name);
    continue;
  }
  paired += 1;
  const tsSet = new Set(tsFields);
  const rustSet = new Set(rust.fields);
  for (const f of tsFields) {
    if (!rustSet.has(f)) {
      problems.push(`${name}.${f}：TS 声明了，Rust（${rust.file}）没有`);
    }
  }
  for (const f of rust.fields) {
    if (!tsSet.has(f)) {
      problems.push(`${name}.${f}：Rust（${rust.file}）有，TS 少了——改 Rust 字段要同步 types.ts`);
    }
  }
}

if (problems.length) {
  console.error("✗ 前后端类型镜像不一致：\n");
  for (const p of problems) console.error("  " + p);
  console.error(
    `\n共 ${problems.length} 条。${TS_FILE.replace(ROOT + "/", "")} 是手写镜像，` +
      `规则见 AGENTS.md「前端」一节。`,
  );
  process.exit(1);
}
console.log(`✓ 前后端类型镜像一致（配对 ${paired} 个 interface / struct）`);
if (unmatched.length) {
  console.log(`提示：${unmatched.length} 个 interface 没有同名 Rust struct（前端独有或定义在别的仓库）：`);
  console.log("  " + unmatched.join("、"));
}
