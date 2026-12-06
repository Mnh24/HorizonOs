//! Adapted from Smithay's "smallvil" example (MIT licence, Copyright (c) 2017 Victor Berger and contributors).

use crate::state::Horizon;
use smithay::{
    desktop::Window,
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
        GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData, MotionEvent, PointerGrab,
        PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
};

pub struct MoveSurfaceGrab {
    pub start_data: PointerGrabStartData<Horizon>,
    pub window: Window,
    pub initial_window_location: Point<i32, Logical>,
    /// Set once a snapped or maximised window got its old size back.
    pub unsnapped: bool,
}

/// How far the pointer must move before a snapped window lets go.
const UNSNAP_DISTANCE: f64 = 12.0;

impl PointerGrab<Horizon> for MoveSurfaceGrab {
    fn motion(
        &mut self,
        data: &mut Horizon,
        handle: &mut PointerInnerHandle<'_, Horizon>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        // While the grab is active, no client has pointer focus
        handle.motion(data, None, event);

        let delta = event.location - self.start_data.location;
        if !self.unsnapped && (delta.x.abs() + delta.y.abs()) > UNSNAP_DISTANCE {
            self.unsnapped = true;
            let old_width = f64::from(self.window.geometry().size.w.max(1));
            if let Some(width) = data.unsnap_for_drag(&self.window) {
                // Keep the pointer at the same place across the title bar.
                let grabbed = self.start_data.location.x - f64::from(self.initial_window_location.x);
                let kept = grabbed * f64::from(width) / old_width;
                self.initial_window_location.x = (self.start_data.location.x - kept).round() as i32;
            }
        }
        let new_location = self.initial_window_location.to_f64() + delta;
        data.space
            .map_element(self.window.clone(), new_location.to_i32_round(), true);
        let preview = data.zone_at(event.location).and_then(|zone| data.zone_area(zone));
        if preview != data.snap_preview {
            data.snap_preview = preview;
        }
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

        // The button is a button code as defined in the
        // Linux kernel's linux/input-event-codes.h header file, e.g. BTN_LEFT.
        const BTN_LEFT: u32 = 0x110;

        if !handle.current_pressed().contains(&BTN_LEFT) {
            // Let go at a screen edge or corner: snap there.
            let pointer = handle.current_location();
            let zone = data
                .snap_preview
                .is_some()
                .then(|| data.zone_at(pointer))
                .flatten();
            // No more buttons are pressed, release the grab.
            handle.unset_grab(self, data, event.serial, event.time, true);
            if let Some(zone) = zone {
                data.snap_to(&self.window, zone);
            }
            data.redraw();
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

    fn unset(&mut self, data: &mut Horizon) {
        if data.snap_preview.take().is_some() {
            data.redraw();
        }
    }
}
