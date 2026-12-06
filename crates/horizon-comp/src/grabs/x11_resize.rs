//! Resizing an X11 window by its edge (Wine draws its own borders and asks
//! the window manager to do the resizing).

use crate::state::Horizon;
use smithay::{
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
        GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData, MotionEvent, PointerGrab,
        PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle, Size},
    xwayland::{xwm::ResizeEdge, X11Surface},
};

pub struct X11ResizeGrab {
    pub start_data: PointerGrabStartData<Horizon>,
    pub window: smithay::desktop::Window,
    pub surface: X11Surface,
    pub edge: ResizeEdge,
    pub initial: Rectangle<i32, Logical>,
}

/// Smaller than this, a window cannot be made.
const MIN_SIZE: i32 = 120;

/// The new place and size of `initial` when its `edge` is dragged by `(dx, dy)`.
pub fn resized(
    initial: Rectangle<i32, Logical>,
    edge: ResizeEdge,
    dx: i32,
    dy: i32,
) -> Rectangle<i32, Logical> {
    let (left, right, top, bottom) = match edge {
        ResizeEdge::Top => (false, false, true, false),
        ResizeEdge::Bottom => (false, false, false, true),
        ResizeEdge::Left => (true, false, false, false),
        ResizeEdge::Right => (false, true, false, false),
        ResizeEdge::TopLeft => (true, false, true, false),
        ResizeEdge::TopRight => (false, true, true, false),
        ResizeEdge::BottomLeft => (true, false, false, true),
        ResizeEdge::BottomRight => (false, true, false, true),
    };
    let mut rect = initial;
    if left {
        let w = (initial.size.w - dx).max(MIN_SIZE);
        rect.loc.x = initial.loc.x + initial.size.w - w;
        rect.size.w = w;
    } else if right {
        rect.size.w = (initial.size.w + dx).max(MIN_SIZE);
    }
    if top {
        let h = (initial.size.h - dy).max(MIN_SIZE);
        rect.loc.y = initial.loc.y + initial.size.h - h;
        rect.size.h = h;
    } else if bottom {
        rect.size.h = (initial.size.h + dy).max(MIN_SIZE);
    }
    rect
}

impl PointerGrab<Horizon> for X11ResizeGrab {
    fn motion(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        handle.motion(data, None, event);
        let delta = event.location - self.start_data.location;
        let rect = resized(self.initial, self.edge, delta.x as i32, delta.y as i32);
        let _ = self
            .surface
            .configure(Rectangle::new(rect.loc, Size::from((rect.size.w, rect.size.h))));
        data.space.map_element(self.window.clone(), rect.loc, true);
        data.redraw();
    }

    fn relative_motion(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if handle.current_pressed().is_empty() {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(&mut self, data: &mut Horizon, handle: &mut PointerInnerHandle<'_, Horizon>, details: AxisFrame) {
        handle.axis(data, details)
    }

    fn frame(&mut self, data: &mut Horizon, handle: &mut PointerInnerHandle<'_, Horizon>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event)
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event)
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event)
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event)
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event)
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event)
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event)
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event)
    }

    fn start_data(&self) -> &PointerGrabStartData<Horizon> {
        &self.start_data
    }

    fn unset(&mut self, _: &mut Horizon) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizes_from_each_edge() {
        let start = Rectangle::new((100, 100).into(), (400, 300).into());
        let r = resized(start, ResizeEdge::BottomRight, 50, 20);
        assert_eq!((r.loc.x, r.loc.y, r.size.w, r.size.h), (100, 100, 450, 320));
        let r = resized(start, ResizeEdge::TopLeft, 30, 40);
        assert_eq!((r.loc.x, r.loc.y, r.size.w, r.size.h), (130, 140, 370, 260));
        // Not smaller than the minimum; the right edge stays put.
        let r = resized(start, ResizeEdge::Left, 1000, 0);
        assert_eq!((r.loc.x, r.size.w), (100 + 400 - MIN_SIZE, MIN_SIZE));
    }
}
