//! The frame of the window for fingers (spec `native-desktop-ui`).

use cerbruno_shell::Side;
use cerbruno_testkit::{TestHome, Ui};

/// A phone with a vault of one page, which is open.
fn phone(home: &TestHome) -> Ui {
    let vault = home.vault("notes");
    let id = vault.page("Plans", "137 plans");
    let mut ui = Ui::open_page(home, &vault, &id, &[]);
    ui.phone();
    ui
}

#[test]
fn the_toolbar_grows_for_a_finger_and_shrinks_for_the_mouse() {
    let home = TestHome::new();
    let mut ui = phone(&home);
    ui.fits_fingers("the toolbar");
    let with_fingers = ui.look("toolbar").rect[3];
    ui.hover("button", "More actions");
    ui.frame(0.0);
    let with_mouse = ui.look("toolbar").rect[3];
    assert!(with_fingers > with_mouse, "{with_fingers} {with_mouse}");
    ui.tap("button", "More actions");
    assert_eq!(ui.look("toolbar").rect[3], with_fingers);
    ui.frame(0.5);
    ui.fits_fingers("the menu");
}

#[test]
fn a_swipe_opens_and_closes_the_tree() {
    let home = TestHome::new();
    let mut ui = phone(&home);
    let open = ui.shell().target().clone();
    assert!(!ui.shell().panel_shown(Side::Tree));
    ui.swipe((4.0, 300.0), (30.0, 300.0));
    assert!(!ui.shell().panel_shown(Side::Tree), "not far enough");
    ui.swipe((4.0, 300.0), (200.0, 300.0));
    assert!(ui.shell().panel_shown(Side::Tree));
    ui.frame(0.5);
    ui.fits_fingers("the drawer");
    ui.swipe((200.0, 400.0), (190.0, 250.0));
    assert!(ui.shell().panel_shown(Side::Tree), "that was no swipe left");
    ui.swipe((200.0, 300.0), (40.0, 300.0));
    assert!(!ui.shell().panel_shown(Side::Tree));
    assert_eq!(ui.shell().target(), &open);
}

#[test]
fn nothing_is_below_the_bars_or_the_keyboard() {
    let home = TestHome::new();
    let mut ui = phone(&home);
    ui.rt.set_safe_area([32.0, 0.0, 24.0, 0.0]);
    ui.frame(0.0);
    assert_eq!(ui.look("toolbar").rect[1], 32.0);
    let main = ui.look("main").rect;
    assert_eq!(main[1] + main[3], 640.0 - 24.0);
    // The keyboard covers the bar at the bottom too.
    ui.rt.set_keyboard_inset(300.0);
    ui.frame(0.0);
    let main = ui.look("main").rect;
    assert_eq!(main[1] + main[3], 640.0 - 300.0);
    // So does a dialog stand above it.
    ui.keys("ctrl+q");
    ui.frame(0.5);
    for key in ["quit-no", "quit-yes"] {
        let [_, y, _, h] = ui.look(key).visible;
        assert!(h > 40.0 && y > 32.0 && y + h < 340.0, "{key} {y} {h}");
    }
    ui.fits_fingers("the question");
}
