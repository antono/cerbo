//! The window around a [`Shell`].

use rune::{App, AppSpec, CloseResponse, Titlebar, WindowOptions};

use crate::{Event, Shell, frame, keys, toolbar, window};

/// The smallest window everything still fits in.
const MIN_SIZE: (f32, f32) = (360.0, 480.0);

/// For a window, or for a headless test.
pub fn app(shell: Shell) -> App<Shell> {
    rune::text::add_static_font(include_bytes!("../assets/IBMPlexMono-Regular.ttf"));
    let size = window::start_size(shell.settings());
    let scheme = shell.theme().scheme();
    let titlebar = Titlebar::new(toolbar::HEIGHT)
        .own_frame(true)
        .controls(false);
    let spec = AppSpec {
        setup: Some(Shell::set_waker),
        poll: Some(Shell::poll),
        on_key: Some(keys::offer),
        // Bundled, so code looks the same on every system; Inter comes with Rune.
        families: ("Inter", "IBM Plex Mono"),
        ..AppSpec::without_init("Cerbo", size, frame::view)
    };
    spec.with_state(shell)
        .titlebar(titlebar)
        .color_scheme(scheme)
        .app_id("cerbo-rune")
        .window_options(WindowOptions::default().min_size(MIN_SIZE))
        .on_key_capture(keys::run_action)
        .on_ime(Shell::keep_ime)
        .on_focus(|s, focused, tx| {
            if !focused {
                s.window.menu = None;
                if s.is_mobile() {
                    s.save_in_background(tx);
                }
            } else if s.vault.is_none() {
                // Another window may have added or removed one.
                s.look_for_vaults();
            }
            s.emit(Event::Focused(focused), tx);
        })
        .on_close_request(|s, tx| {
            if s.close_requested(tx) {
                CloseResponse::Close
            } else {
                CloseResponse::Defer
            }
        })
        .on_quit(Shell::last_save)
}
