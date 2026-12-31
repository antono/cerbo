//! The touchpad pinch on Linux (spec `touchpad-pinch`). WebKitGTK zooms its
//! whole page from the native gesture and tells the page nothing, so the app
//! stops the event first and hands it to the page, which zooms what is under
//! the pointer (`src/lib/touchpad-pinch.ts`).

use gtk::gdk;
use gtk::prelude::*;
use std::cell::Cell;
use tauri::Emitter;

const EVENT: &str = "touchpad-pinch";

#[derive(Clone, serde::Serialize)]
struct Pinch {
    /// The pointer's place as a share (0..1) of the view's width and height.
    x: f64,
    y: f64,
    /// The scale since the gesture's previous event.
    factor: f64,
}

/// The scale since `last`; 1 when either is not a usable scale.
fn step(last: f64, scale: f64) -> f64 {
    let factor = scale / last;
    if factor.is_finite() && factor > 0.0 { factor } else { 1.0 }
}

/// Keep `window`'s webview from zooming on a pinch; send the pinch to the page.
pub fn hand_to_page(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let page = window.clone();
    window.with_webview(move |webview| {
        // The scale of the gesture's previous event; GDK counts from its begin.
        let last = Cell::new(1.0);
        // GTK emits `event` before WebKit's own gesture sees the event.
        webview.inner().connect_event(move |view, event| {
            let Some(pinch) = event.downcast_ref::<gdk::EventTouchpadPinch>() else {
                return gtk::glib::Propagation::Proceed;
            };
            if pinch.as_ref().phase as i32 != gdk::ffi::GDK_TOUCHPAD_GESTURE_PHASE_UPDATE {
                last.set(1.0);
                return gtk::glib::Propagation::Stop;
            }
            let factor = step(last.replace(pinch.scale()), pinch.scale());
            let (x, y) = pinch.position();
            let (width, height) = (view.allocated_width().max(1), view.allocated_height().max(1));
            let _ = page.emit(EVENT, Pinch { x: x / f64::from(width), y: y / f64::from(height), factor });
            gtk::glib::Propagation::Stop
        });
    })
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn a_step_is_the_scale_since_the_last_event() {
        assert_eq!(step(1.0, 1.25), 1.25);
        assert_eq!(step(2.0, 1.0), 0.5);
        assert_eq!(step(0.0, 1.0), 1.0);
        assert_eq!(step(1.0, 0.0), 1.0);
    }
}
