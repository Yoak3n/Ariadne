//! state 功能纵切：11 表读侧投影 + 材料阅读窗（抽屉与状态视图共用）。

mod reader;
mod view;

pub(crate) use reader::{MaterialSelected, ReaderView};
pub(crate) use view::{SnapshotView, TermAsked};
