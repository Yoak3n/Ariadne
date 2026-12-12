//! 知识地图：课程 → 章 → 节的阅读序，二级页面各看一层。
//!
//! 一级只列 7 张章卡与先学顺序；点进一章才铺开它的节。依赖关系不再画成
//! 跨图长线——不显然的前置在节行内用文字标出，其余由阅读序本身说明。

mod chapter;
mod links;
mod overview;
mod parts;
mod view;

pub(crate) use view::{GraphEditRequested, GraphView, NodeSelected};
