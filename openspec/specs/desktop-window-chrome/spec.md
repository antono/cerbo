# desktop-window-chrome Specification

## Purpose
Defines the window chrome Cerbo draws itself instead of the operating system's frame: the title bar (the window toolbar), window dragging, resizing, corners and the in-app close button.

## Requirements

### Requirement: Window opens without a native frame

The desktop app's main window SHALL open without native window decorations on every desktop platform, so no system title bar or system close button is shown.

#### Scenario: Start the app
- **WHEN** the user starts the desktop app
- **THEN** the window SHALL have no native title bar
- **THEN** the app's own window toolbar, defined by `desktop-window-toolbar`, SHALL be visible at the top

### Requirement: App-drawn title bar

The app SHALL draw a title bar, the window toolbar, across the full width of the window, above the sidebar and the editor. In a wide or medium window it SHALL show the active vault name; in a narrow window the vault control is in the tree drawer. It SHALL NOT show the open page's title or path: the window title SHALL name them, as "<page> — <vault>". Pressing and moving the pointer on the toolbar's empty area SHALL move the window, and double-clicking that area SHALL toggle between maximized and restored. Controls inside it SHALL keep working normally and SHALL NOT start a drag.

#### Scenario: Move the window
- **WHEN** the user drags the empty area of the title bar
- **THEN** the window SHALL follow the pointer

#### Scenario: Maximize by double-click
- **WHEN** the user double-clicks the empty area of the title bar
- **THEN** the window SHALL maximize, and a second double-click SHALL restore it

#### Scenario: Title follows navigation
- **WHEN** the user opens the page "Index" in the vault "Notes"
- **THEN** the title bar SHALL show "Notes" and SHALL NOT show "Index"
- **THEN** the window title SHALL be "Index — Notes"

### Requirement: Close button inside the app

The toolbar SHALL end with a close button at its top-right corner, set apart from the other controls by a separator. It SHALL be reachable with the keyboard, SHALL have the accessible name "Quit Cerbo", and SHALL start the application exit flow defined by `application-lifecycle`. It SHALL be the only window button: there SHALL be no minimize or maximize buttons. No other control in the window SHALL use the same ✕ glyph.

#### Scenario: Close button visible
- **WHEN** the app window is open, in any theme and at its minimum width
- **THEN** the close button SHALL be visible at the top-right corner

#### Scenario: Close button is the only window control
- **WHEN** the user looks at the toolbar
- **THEN** it SHALL contain no minimize or maximize button

#### Scenario: Hiding a panel is not a close button
- **WHEN** the right panel is shown
- **THEN** it SHALL have no ✕ button, and it SHALL be hidden with the toolbar's right panel toggle

### Requirement: Window stays resizable without a frame

The window SHALL be resizable from all four edges and all four corners while it is not maximized, with the matching resize cursor shown on hover. While the window is maximized, the edges SHALL NOT start a resize.

#### Scenario: Resize from the bottom-right corner
- **WHEN** the user drags the bottom-right corner of a restored window
- **THEN** the window SHALL grow or shrink in both directions

#### Scenario: Edges inactive when maximized
- **WHEN** the window is maximized and the user drags an edge
- **THEN** the window size SHALL NOT change

#### Scenario: Window size is still remembered
- **WHEN** the user resizes the window, quits and restarts the app
- **THEN** the window SHALL open with the saved size

### Requirement: Window corners and shadow

The app SHALL NOT draw its own outline around the window. The window SHALL ask the system for a shadow, which Windows and macOS draw; on Linux the compositor decides. While the window is neither maximized nor fullscreen, its corners SHALL be rounded. While it is maximized or fullscreen, and on a phone, the corners SHALL be square.

#### Scenario: Restored window has rounded corners
- **WHEN** the window is restored
- **THEN** its corners SHALL be rounded and no outline SHALL be drawn by the app

#### Scenario: Maximized window has square corners
- **WHEN** the user maximizes the window
- **THEN** the corners SHALL be square
- **THEN** they SHALL be rounded again when the window is restored
