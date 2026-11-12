//! 画布视口：拖动平移 + 滚轮缩放（无限画布）。
//!
//! 平移不走滚动偏移：滚动范围被「内容 − 视口」夹住——树一屏放得下时竖着拖不动，
//! 窗口越宽横向可拖范围越小（实测只剩上下能动）。会话树与知识图谱两张画布共用这一份。

use gpui::{point, px, Pixels, Point};

/// 缩放下限 / 上限（与 web 版画布同一量级）。
pub(crate) const MIN_ZOOM: f32 = 0.3;
pub(crate) const MAX_ZOOM: f32 = 2.0;

/// 一次拖动平移：按下时的光标位置 + 当时的画布位移。
#[derive(Clone, Copy)]
pub(crate) struct PanState {
    start: Point<gpui::Pixels>,
    base: Point<gpui::Pixels>,
}

impl PanState {
    /// 按下：记住光标与当时的画布位移。
    pub(crate) fn begin(start: Point<gpui::Pixels>, base: Point<gpui::Pixels>) -> Self {
        Self { start, base }
    }

    /// 拖动：新位移 = 按下时的位移 + 光标位移（不夹取，任意方向可拖）。
    pub(crate) fn apply(&self, position: Point<gpui::Pixels>) -> Point<gpui::Pixels> {
        self.base + (position - self.start)
    }

    /// 是否已经拖出「算点击」的阈值。
    pub(crate) fn moved(&self, position: Point<gpui::Pixels>) -> bool {
        let delta = position - self.start;
        delta.x.abs() > px(3.0) || delta.y.abs() > px(3.0)
    }
}

/// 视口适配（web `shared/lib/fit.ts` 同口径）：内容包围盒 → (缩放, 位移)。
///
/// 横向**左对齐**、纵向居中：树是「根在左、分支往右长」，居中会让根漂在一片空白中间。
/// 缩放上限 1（放大只会让卡片变糊），下限取 [`MIN_ZOOM`]；量不到尺寸时返回 `None`，不猜。
///
/// `content` 是内容坐标系里的包围盒 `(min_x, min_y, width, height)`——左支线在负 x 上，
/// 所以最小坐标要单列，适配时把这段位移补回来。
pub(crate) fn fit(
    view_w: f32,
    view_h: f32,
    content: (f32, f32, f32, f32),
) -> Option<(f32, Point<Pixels>)> {
    const PAD: f32 = 32.0;
    let (min_x, min_y, width, height) = content;
    if view_w <= 0.0 || view_h <= 0.0 || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let raw = ((view_w - PAD * 2.0) / width)
        .min((view_h - PAD * 2.0) / height)
        .min(1.0);
    let zoom = raw.clamp(MIN_ZOOM, MAX_ZOOM);
    let pan = point(
        px(PAD - min_x * zoom),
        px((view_h - height * zoom) / 2.0 - min_y * zoom),
    );
    Some((zoom, pan))
}

/// 滚轮缩放：以光标为不动点，返回 (新缩放, 新位移)。
///
/// `cursor` 是相对画布左上角的光标位置；`delta` 是垂直滚轮增量
/// （向上滚为正 → 放大）。内容点 c = (cursor − pan) / zoom，
/// 缩放后令它仍落在光标处：pan' = cursor − c × zoom'。
pub(crate) fn zoom_at(
    zoom: f32,
    pan: Point<gpui::Pixels>,
    cursor: Point<gpui::Pixels>,
    delta: f32,
) -> (f32, Point<gpui::Pixels>) {
    let factor = (delta * 0.0015).exp();
    let next = (zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    if (next - zoom).abs() < f32::EPSILON {
        return (zoom, pan);
    }
    let cx = (f32::from(cursor.x) - f32::from(pan.x)) / zoom;
    let cy = (f32::from(cursor.y) - f32::from(pan.y)) / zoom;
    let next_pan = point(
        px(f32::from(cursor.x) - cx * next),
        px(f32::from(cursor.y) - cy * next),
    );
    (next, next_pan)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use gpui::prelude::*;
    use gpui::{
        div, point, px, size, Context, IntoElement, Modifiers, MouseButton, Render, TestAppContext,
        VisualTestContext, Window,
    };

    struct Probe {
        /// 与测试共享的画布位移（读到就是渲染用的那个值）。
        pan: Rc<RefCell<Point<gpui::Pixels>>>,
        drag: Option<PanState>,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let pan = *self.pan.borrow();
            div()
                .id("pan-probe")
                .relative()
                .size_full()
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this: &mut Self, ev: &gpui::MouseDownEvent, _, _| {
                        this.drag = Some(PanState::begin(ev.position, *this.pan.borrow()));
                    }),
                )
                .on_mouse_move(
                    cx.listener(|this: &mut Self, ev: &gpui::MouseMoveEvent, _, _| {
                        if let Some(drag) = this.drag {
                            *this.pan.borrow_mut() = drag.apply(ev.position);
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this: &mut Self, _, _, _| {
                        this.drag = None;
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(f32::from(pan.x)))
                        .top(px(f32::from(pan.y)))
                        .w(px(100.0))
                        .h(px(1000.0)),
                )
        }
    }

    /// 适应窗口：内容放得下时不放大（上限 1），横向左对齐、纵向居中，负坐标补位移。
    #[test]
    fn fit_keeps_scale_at_most_one_and_left_aligns() {
        // 卡片包围盒：起点 (24, 120)、240×96；视口 800×600。
        let (zoom, pan) = fit(800.0, 600.0, (24.0, 120.0, 240.0, 96.0)).unwrap();
        assert_eq!(zoom, 1.0, "放得下就不放大");
        assert_eq!(
            f32::from(pan.x),
            32.0 - 24.0,
            "左对齐：内容最小 x 落在左留白"
        );
        assert_eq!(f32::from(pan.y), (600.0 - 96.0) / 2.0 - 120.0, "纵向居中");
    }

    /// 内容比视口大：缩到放得下；量不到视口尺寸就不适配（不猜）。
    #[test]
    fn fit_shrinks_to_viewport_and_ignores_unmeasured() {
        let (zoom, _) = fit(800.0, 600.0, (0.0, 0.0, 4000.0, 3000.0)).unwrap();
        assert!(zoom < 1.0);
        assert!(zoom >= MIN_ZOOM);
        assert_eq!(fit(0.0, 600.0, (0.0, 0.0, 100.0, 100.0)), None);
        assert_eq!(fit(800.0, 0.0, (0.0, 0.0, 100.0, 100.0)), None);
    }

    /// 滚轮缩放以光标为不动点：光标下的内容点缩放前后落在同一处。
    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let pan = point(px(40.0), px(20.0));
        let cursor = point(px(200.0), px(150.0));
        let before_x = (200.0 - 40.0) / 1.0;
        let before_y = (150.0 - 20.0) / 1.0;

        let (zoom, next_pan) = zoom_at(1.0, pan, cursor, 120.0);
        assert!(zoom > 1.0, "向上滚应当放大");
        let after_x = (200.0 - f32::from(next_pan.x)) / zoom;
        let after_y = (150.0 - f32::from(next_pan.y)) / zoom;
        assert!((before_x - after_x).abs() < 0.01);
        assert!((before_y - after_y).abs() < 0.01);
    }

    /// 按住左键往任意方向拖：画布位移跟着光标走（横竖都不受限）。
    #[gpui::test]
    fn drag_moves_the_canvas_in_any_direction(cx: &mut TestAppContext) {
        let pan = Rc::new(RefCell::new(point(px(0.0), px(0.0))));
        let handle = cx.open_window(size(px(200.0), px(200.0)), {
            let pan = pan.clone();
            move |_, _| Probe { pan, drag: None }
        });
        let mut cx = VisualTestContext::from_window(handle.into(), cx);
        cx.run_until_parked();

        cx.simulate_mouse_down(
            point(px(100.0), px(100.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            point(px(130.0), px(50.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        assert_eq!(*pan.borrow(), point(px(30.0), px(-50.0)));
    }
}
