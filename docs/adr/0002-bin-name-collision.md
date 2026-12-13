# ADR-0002：`src-tauri` 的包名必须是 `ariadne-desktop`

- 状态：**已失效**（2026-11-12 起）——`src-tauri` 与 Tauri 桌面端已整体删除，仓库收敛为 gpui 单栈；
  桌面端二进制现为 `ariadne-gpui`（`crates/ariadne-gpui`），与 CLI 的 `ariadne` 不再同名。
  现行口径见 [AGENTS.md](../../AGENTS.md) 的「二进制名」。下面保留决策原文。
- 原状态：已采纳（2026-10 初，踩坑后固化）
- 相关：[AGENTS.md](../../AGENTS.md) 目标模块图 · [`docs/handoff.md`](../handoff.md) §4.2

## 背景

对外交付的 CLI 就叫 `ariadne`，所以 `crates/ariadne-pipeline` 里声明了：

```toml
[[bin]]
name = "ariadne"
```

而 Cargo 的产物路径只看**二进制名**，不看包名：两个包产出同名 bin 就会写同一个
`target/debug/ariadne.exe`。

实测现象：跑一次 `cargo build -p ariadne-pipeline`，Tauri 应用的可执行文件就被 CLI 覆盖；
随后 `cargo tauri dev` 起的是 CLI 并立刻退出（exit code 2）。这类问题不报错、只是行为诡异，
排查成本很高。Tauri 官方模板里那条 `_lib` 后缀注释（rust-lang/cargo#8519）是同一类坑的另一半。

## 决策

- `src-tauri` 的 `[package] name` 固定为 **`ariadne-desktop`**，不得改回 `ariadne`。
- `[lib] name = "ariadne_lib"`（Tauri 模板约定，避免 lib/bin 重名，Windows 上尤其必要）。
- 安装包显示名由 `tauri.conf.json` 的 `productName` 决定，仍是 `Ariadne`——包名不影响用户看到的名字。
- `Cargo.toml` 里保留一段注释解释原因，避免后人「统一命名」时把它改回去。

## 当时排除的方案

- **把 CLI 改名为 `ariadne-cli`**：对外命令名是用户定的（`ariadne`），不改。
- **给 CLI 加 `required-features` 或让 desktop 与 CLI 互斥编译**：仍然共享同一产物名，
  只是把覆盖时机推后；且 `tauri-cli` 会无条件打包所有 `[[bin]]`（jan 仓库的 Cargo.toml 有同款注释）。

## 后果

- 两个可执行文件可以共存：`target/debug/ariadne.exe`（CLI）与 `target/debug/ariadne-desktop.exe`。
- 看到包名与产品名不一致时不要「顺手统一」——那是这条 ADR 的内容。
