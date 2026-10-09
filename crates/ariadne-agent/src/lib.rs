//! ariadne-agent —— Ariadne 自有的 agent 能力层。
//!
//! 分层：cos 只提供框架（契约 + 装配 + 会话事实源），本 crate 实现插件侧：
//! - [`driver`]：turn/step 驱动器（注册为 `ariadne-loop`，用 `RunConfig.agent_driver` 选择）；
//! - [`tools`]：通用工具（文件读写 / 目录 / glob / 网页抓取与爬取）；
//! - [`toolbox`]：按能力（文件 / 网络）产出工具子集；
//! - [`builtin`]：不同能力的现成 agent 画像；
//! - [`profile`]：把「提示词段 + 工具集 + 模型选项」组装成一个 agent。
//!
//! **链接锚点**：驱动器用 `agent_factory!` 做 inventory 静态注册，
//! 调用方必须引用本 crate（装配时调 [`anchor`]），否则注册表会被链接器丢弃。

#![warn(missing_docs)]

pub mod builtin;
pub mod domain;
pub mod driver;
pub mod profile;
pub mod toolbox;
pub mod tools;

pub use driver::signal::RunSignal;
pub use driver::ARIADNE_LOOP_DRIVER_ID;

/// 链接锚点：引用驱动 id，保证 [`driver`] 的 `agent_factory!` 静态注册表被链接。
///
/// 装配前调用一次（`ariadne-pipeline` 的组装点、[`profile::assemble`] 内部都会调）。
pub fn anchor() -> &'static str {
    driver::anchor()
}
