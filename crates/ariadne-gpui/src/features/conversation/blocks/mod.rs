//! 教学块渲染：callout / quiz / chart 三种块的视图与纯逻辑。

mod callout;
mod chart;
mod quiz;
mod quiz_shared;
mod quiz_static;
mod view;

pub(crate) use view::{render_live, TeachingReply};

#[cfg(test)]
mod tests;
