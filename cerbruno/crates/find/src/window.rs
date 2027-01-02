//! Which window of this crate is open. There is one at a time.

use cerbruno_shell::{Shell, widgets};
use rune::{Cx, El, Tx, col, el};
use rune_kit::{Kit, headless};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Search,
    Console,
    Help,
    About,
}

#[derive(Default)]
pub struct Open(Option<Window>);

pub fn open(s: &Shell) -> Option<Window> {
    s.get::<Open>().0
}

/// Open `window` in place of any other dialog.
pub fn show(s: &mut Shell, window: Window, tx: &mut Tx) {
    s.close_dialogs(tx);
    s.get_mut::<Open>().0 = Some(window);
    s.modal(true);
}

/// Close what is open here.
pub fn close(s: &mut Shell) {
    if s.get_mut::<Open>().0.take().is_some() {
        s.modal(false);
    }
}

/// Close `window` if it is open. False when it was not.
pub fn closed(s: &mut Shell, window: Window) -> bool {
    let is_open = open(s) == Some(window);
    if is_open {
        close(s);
    }
    is_open
}

/// The place of a window whose upper edge stays where it is while its content
/// grows: the kit puts a dialog in the middle, where a list would jump.
pub struct Frame {
    pub key: &'static str,
    pub label: &'static str,
    pub width: f32,
    /// The upper edge, as a part of the height of the app's window.
    pub top: f32,
    /// How high it can get, as a part of that height.
    pub height: f32,
}

impl Frame {
    pub fn build(self, cx: &Cx<Shell>, k: &Kit, content: El, layer: &mut Vec<El>) {
        let (w, h) = widgets::room(cx);
        // Without the shield a press on a text would give the focus back to the
        // field, and with that the selection would be gone at once.
        let panel = col()
            .child(headless::dialog_focus_shield())
            .child(content.w_full().min_h(0.0).shrink())
            .w(self.width.min(w - 24.0))
            .max_h((h * self.height).round())
            .shrink()
            .min_h(0.0)
            .radius(12.0)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_base)
            .shadow(8.0, 32.0, k.c.black.alpha(0.25));
        headless::Dialog::new(self.key)
            .open(true)
            .modal(true)
            .click_outside(true)
            .label(self.label)
            .scrim(el().fill(k.c.scrim))
            .layer_box(
                col()
                    .w_full()
                    .h_full()
                    .pt((h * self.top).round())
                    .items_center(),
            )
            .content(panel)
            .on_close(close)
            .build(layer);
    }
}
