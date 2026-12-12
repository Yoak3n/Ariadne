//! state 功能纵切：资料抽屉（当前选中节的卡片 / 术语 / 材料）+ 材料阅读窗。

mod mentions;
mod panel;
mod reader;
mod sections;
mod terms;
mod view;

pub(crate) use reader::{MaterialSelected, ReaderView};
pub(crate) use view::{ShowInMap, SnapshotView, TermAsked};
