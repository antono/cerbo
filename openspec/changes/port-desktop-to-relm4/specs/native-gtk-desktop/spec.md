## ADDED Requirements

### Requirement: Native desktop binary
The project SHALL provide a desktop application `cerbo-gtk` whose interface is built with GTK 4 and which loads no web engine.

#### Scenario: Start with an existing vault
- **WHEN** a person who has a registered vault starts `cerbo-gtk`
- **THEN** the window opens with the last used vault and its page tree

#### Scenario: No web engine
- **WHEN** the libraries loaded by the running application are listed
- **THEN** none of them is WebKitGTK

### Requirement: Parity with the current desktop
The application SHALL reproduce at least 90% of the current desktop's functions, weighted as in the inventory of the change `port-desktop-to-relm4`. A function counts only when it works in the running application.

#### Scenario: Parity is counted
- **WHEN** `parity.py` runs over the inventory and the parity files
- **THEN** the total is 90% or more

### Requirement: GNOME interface guidelines
The interface SHALL follow the GNOME Human Interface Guidelines and SHALL be built from libadwaita widgets wherever libadwaita has one for the purpose. For this application that takes precedence over the looks described in `desktop-window-chrome`, `desktop-window-toolbar`, `desktop-responsive-layout`, `design-tokens`, `icon-system`, `theme-management` and `modal-confirmation-dialogs`; the functions in those specs remain.

#### Scenario: Follow the system style
- **WHEN** the person changes the system's dark style or accent colour while the application follows the system
- **THEN** the application changes with it without a restart

#### Scenario: Window buttons
- **WHEN** the window opens
- **THEN** its header bar shows the window buttons in the system's layout

#### Scenario: Question before a permanent action
- **WHEN** the person starts an action that cannot be undone
- **THEN** an `AdwAlertDialog` asks, with a destructive button named after the action and Cancel as the response to Esc

#### Scenario: Narrow window
- **WHEN** the window is 360 pixels wide
- **THEN** the side panels are collapsed, every function stays reachable and nothing is cut off

#### Scenario: Automatic check
- **WHEN** `desktop/hig-check.sh` runs
- **THEN** it finds no literal colours and no replaced or deprecated widgets without a stated reason

### Requirement: Cerbo links are the only internal links
The application SHALL write and follow internal links only as `[Text](cerbo:///<uuid>)` and the other forms of the `cerbo-uri-scheme` spec. `[[Title]]` and `![[file]]` SHALL be shown as the plain text they are, in both modes. For this application that takes precedence over the wikilink parts of `markdown-rendering`, `live-preview-editing`, `slug-resolution`, `wikilink-editing`, `wikilink-autocomplete` and `cerbo-link-resolution`. Importing a vault still rewrites wikilinks to `cerbo:` links.

#### Scenario: Double brackets in a page
- **WHEN** a page contains `[[Index]]` and a page titled `Index` exists
- **THEN** both modes show the text `[[Index]]`, without a link

#### Scenario: Insert a link by typing
- **WHEN** the person types `[` or `[[` and picks an object
- **THEN** the page's text contains `[Title](cerbo:///<uuid>)`

### Requirement: Quit without a needless question
The application SHALL quit at once when nothing would be lost, and SHALL ask only when unsaved temporary objects or a failed save would be. For this application that takes precedence over the quit prompt of `application-lifecycle`.

#### Scenario: Nothing to lose
- **WHEN** everything is saved and the person closes the window
- **THEN** the application quits without a question

#### Scenario: Temporary objects are open
- **WHEN** an unsaved temporary object exists and the person quits
- **THEN** a dialog names it and offers to save it to the vault

### Requirement: Shared data
The application SHALL use the same configuration, cache, vault files and daemon as the current desktop and the CLI, so that a person can change between them.

#### Scenario: Change between the desktops
- **WHEN** a page is edited in `cerbo-gtk`, the application is closed and the current desktop opens the vault
- **THEN** the page shows the edited text and the same vault is active

### Requirement: Page text is kept exactly
The editor SHALL write back the exact Markdown of a page, changing only what the person changed.

#### Scenario: Save without edits
- **WHEN** a page is opened, shown in both modes and saved without an edit
- **THEN** the bytes of its file are the same as before

### Requirement: Responsive typing on large pages
Typing SHALL stay fluid on a page of 200 KB.

#### Scenario: Key latency
- **WHEN** keys are typed into a page of 200 KB in a release build
- **THEN** the median time from key to painted frame is at most 33 ms

### Requirement: End-to-end suite
The application SHALL have an end-to-end suite that drives the real binary with keyboard and pointer events, covers every area on a desktop-sized and a phone-sized window, and runs tests in parallel without shared state.

#### Scenario: Two runs at once
- **WHEN** two runs of the suite are started in different checkouts at the same time
- **THEN** both finish without affecting each other

#### Scenario: Release build has no test socket
- **WHEN** a release build starts with `CERBO_TEST_DRIVER` set
- **THEN** it opens no test socket
