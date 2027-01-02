# Design

## Context

Rune tells in `Cx::touch_controls()` what the person used last, and the widgets of its kit grow to 44 points by themselves. What `cerbruno` draws itself does not. `Kit::touch_controls()` has the same answer wherever there is a `Kit`.

Rune also turns a long press into `on_secondary_press`, and lifts a row that can be dragged when a finger holds it.

## Decisions

1. **The pointer decides, not the width.** A narrow window on a desktop keeps its dense rows, and a tablet with a wide one gets large ones.
2. **One helper in the shell.** `widgets::target(k, points)` is `points`, or 44 for a finger. Crates do not write their own condition for a height.
3. **40 points are checked, 44 are aimed at.** The narrow toolbar has up to eight buttons. At 44 they would need 352 of 360 points without any space between, so they are 40 wide there.
4. **Rune's own audit finds small targets.** `Runtime::a11y_audit_with` with `min_target_size(40)` knows hit areas that are larger than what is drawn. `Ui::small_targets` in the test kit calls it, and the tests of each crate ask in each view and dialog.
5. **A long press on a row of the tree opens its menu,** as `object-tree` asks for a right click. Moving a row with a finger goes through "Move to…" in that menu: one gesture cannot do both, and a row dragged by mistake changes the vault.
6. **Insets in one place.** The frame pads the window by `Cx::safe_area()` and `Cx::keyboard_inset()`. Dialogs get the same room.

## Non-goals

- Packages for Android or mobile Linux.
- Other gestures, such as swiping between pages.

## Risks

- Tests drive Rune's touch input without a device. How it feels has to be tried by hand.
