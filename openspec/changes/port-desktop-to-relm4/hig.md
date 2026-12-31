# GNOME HIG and libadwaita rules

Binding for every widget of `desktop/`. The app must look and behave like a
GNOME application. Where `inventory/` describes how the web version *looks*,
these rules win; what a feature *does* stays as the inventory says.

Sources: https://developer.gnome.org/hig/ and
https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/ (read the page of a
pattern before building it; do not work from memory).

## Order of choice

1. A libadwaita widget. 2. A GTK widget with a stock style class. 3. An own
widget, only where neither exists. Each own widget is listed in
`desktop/README.md` with the reason. Expected ones: canvas board, ontology
graph, Markdown view, live-preview editor, zoom viewer, database cell editing,
context gauge.

## What replaces what

| Web version | Here |
|---|---|
| Frameless window with one own toolbar | `AdwApplicationWindow` with `AdwToolbarView` and `AdwHeaderBar` per pane; window buttons come from the header bar and follow the system's button layout |
| Page name only in the window title | `AdwWindowTitle`: object as title, vault as subtitle; the window title stays `<object> — <vault>` |
| ⋯ menu | Primary menu (`open-menu-symbolic`, F10) with Preferences, Keyboard Shortcuts, About Cerbo last; menus are `GMenu` models in `GtkPopoverMenu` |
| Docked and floating panels | Nested `AdwOverlaySplitView` for the sidebar and the right panel, collapsed by `AdwBreakpoint` |
| Panel tabs | `AdwViewStack` with an Adwaita view switcher |
| Write and Preview switch | `AdwToggleGroup` or a header bar toggle, with the same shortcut |
| Own dialog layer | `AdwDialog`; `AdwAlertDialog` for questions; a dialog becomes a bottom sheet in a narrow window by itself |
| Settings pieces in several places | `AdwPreferencesDialog` with `AdwPreferencesGroup` and rows (`AdwSwitchRow`, `AdwComboRow`, `AdwEntryRow`, `AdwPasswordEntryRow`, `AdwExpanderRow`) |
| Vault info, forms | `AdwDialog` with boxed lists of rows |
| Keyboard help | `AdwShortcutsDialog`, filled from the action registry |
| About | `AdwAboutDialog` |
| Toasts | `AdwToast` in one `AdwToastOverlay`; Undo there where the action can be undone |
| Bars about a state (unfinished move, daemon lost, outside change) | `AdwBanner` |
| Empty and first-run screens | `AdwStatusPage` with one suggested action |
| Spinner | `AdwSpinner` |
| Selects | `AdwComboRow` or `GtkDropDown` |
| Theme toggle | `AdwStyleManager`: Follow System (default), Light, Dark |
| Colours of `src/app.css` | libadwaita CSS variables and style classes; the accent colour is the system's |
| Lucide icons | Symbolic icons of Adwaita and the GNOME icon library; a Lucide icon only where neither has the meaning |
| Fonts | The system's interface and monospace fonts |
| File pickers | `GtkFileDialog` |
| Notifications | `GNotification` |

## Rules

- **Colour**: no literal colours in CSS or code. Only libadwaita variables
  (`--accent-bg-color`, `--window-bg-color`, `--card-bg-color`...). Exceptions:
  syntax colours, drawn from a light and a dark scheme, and colours that are
  part of the person's data. Works with light, dark and high contrast.
- **Style classes** before own CSS: `suggested-action`, `destructive-action`,
  `flat`, `pill`, `circular`, `boxed-list`, `navigation-sidebar`, `card`,
  `toolbar`, `heading`, `caption`, `dim-label`, `numeric`, `monospace`.
- **Spacing** in steps of 6 px (6, 12, 18, 24); content in `AdwClamp` where lines
  would grow too long.
- **Text**: Header Capitalization for buttons, menu items, titles and tabs;
  sentence capitalization for descriptions, labels and messages. Buttons are
  verbs ("Move to Trash", not "OK"). `…` where more input follows.
- **Dialogs**: at most one suggested or destructive button; Cancel is the close
  response; Esc closes. A question only where the action cannot be undone,
  otherwise do it and offer Undo.
- **Keyboard**: everything is reachable with Tab and arrows, focus is always
  visible, no focus traps. Today's shortcuts keep working. The standard ones are
  added where free: Ctrl+comma Preferences, Ctrl+? Keyboard Shortcuts, F9
  sidebar, F10 menu, Ctrl+F find, Ctrl+W close, Ctrl+Q quit. `Ctrl+K`-like
  choices of today win a conflict; list each conflict in the README.
- **Accessibility**: an icon-only button has a tooltip and an accessible label;
  own widgets set role, label and state; state is never shown by colour alone.
- **Adaptive**: usable at 360 x 294 px. Touch targets grow with the pointer.
- **Motion**: libadwaita animations, which respect the system's setting.

## Checked by

- `desktop/hig-check.sh`: fails on literal colours in CSS, `gtk::MessageDialog`,
  `gtk::Dialog`, `gtk::ShortcutsWindow`, `gtk::AboutDialog`, extra top-level
  windows, own toast, spinner or dialog classes, and icon buttons without a
  tooltip. Exceptions carry a comment `hig: <reason>` on the line.
- A review of screenshots of every view, light and dark, wide and narrow,
  against this file before the change is finished.
