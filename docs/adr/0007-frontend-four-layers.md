# ADR-0007：前端四层纵切 + 零依赖分层检查

- 状态：**已失效**（2026-11-12 起）——Vue 前端随 Tauri 桌面端整体删除。只有「规则用脚本强制」
  这一条延续下来：Rust 侧对应 `scripts/check-rust-layers.mjs`；桌面端现行约定见
  [AGENTS.md](../../AGENTS.md) 的「桌面端——按功能纵切」。下面保留决策原文。
- 原状态：已采纳（2026-10-07）
- 相关：[AGENTS.md](../../AGENTS.md) 前端一节 · `scripts/check-layers.mjs`

## 背景

重排应用外壳之前，前端是按**文件种类**组织的：`src/components/`、`src/composables/`、
`src/lib/` 各一堆。同一功能的 UI、状态、纯逻辑分散在三处，改一个功能要横跨整个目录树；
而且没有任何东西阻止 `shared/` 反向引用业务。

同时布局本身也有问题：原先「导航条 + 左右常驻栏」固定吃掉 733px，1440 窗口下主区只剩 707px，
画布永远挤。

## 决策

1. **按功能纵切**：`src/features/<功能>/{components,composables,lib}`，
   一个功能的东西都在一个目录里。当前四个：`conversation` / `graph` / `check` / `state`。
2. **四层 + 侧车**：`root`（App.vue / main.ts）→ `app`（外壳与装配）→ `features` → `shared`（叶子）；
   `dev/bench` 是开发期侧车，业务不许引。
3. **依赖单向**：功能之间不许互引（共用上移 `shared/`）、功能不许引 `app`、业务不许引 `dev`、
   `shared` 不许引上层。
4. **布局只有顶栏 + 主区**；侧栏是**互斥的覆盖式抽屉**，不挤压主区；同一类信息只有一个「家」。
5. **规则用脚本强制**：`scripts/check-layers.mjs`（零依赖、几十毫秒）。它同时把
   `@/`、`~/` 这类别名判为违规——别名一旦引入，只认相对导入的检查会静默失效。

## 当时排除的方案

- **引入 Feature-Sliced Design 全七层 + Steiger**：现有四层是 FSD 依赖规则的**子集**
  （无违规），而仓库没有 ESLint，引入 linter 的成本远大于收益；FSD 官方也说层不必用满。
- **保持按文件种类横切 + ESLint `import/no-restricted-paths`**：横切正是要治理的问题；
  引 ESLint 意味着引入一整套配置与 CI。
- **只写进文档不做检查**：文档里的规则没人会在改 import 时逐条核对——这是本项目
  反复确认过的一条经验（`base/` 杂物间的形成过程就是证据）。

## 后果

- 加功能 = 在 `features/` 下开一个目录，不动 `shared/`。
- 前端的结构规则**有**可执行检查，Rust 侧对应的是 `scripts/check-rust-layers.mjs`
  （见 [docs/code-organization.md](../code-organization.md)）。
- 代价：`shared/` 有被当成杂物间的风险，所以它的人门条件是「被两个以上功能用到，或谁都不属于」。
