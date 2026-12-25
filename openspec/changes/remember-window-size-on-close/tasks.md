## 1. Desktop

- [ ] 1.1 `src-tauri/src/window.rs`: shared bounds extraction for `Window` and `WebviewWindow`, `save_size_for` on a native window, shared `store_bounds`; keep existing `app_exit` behavior
- [ ] 1.2 `src-tauri/src/lib.rs`: save the main window's size on `WindowEvent::CloseRequested` (log a warning on failure), leaving other window events untouched
- [ ] 1.3 Unit tests for the bounds rules remain green; add one for a broken scale/zero size if not covered

## 2. Verification

- [ ] 2.1 e2e `window-size` (desktop): resize the window, close it from the window manager, verify `ui.toml` has the new `windowBounds`, restart and verify the window opens at that size
- [ ] 2.2 Run `cargo test -p cerbo-desktop` (or the desktop crate’s tests), `bun run check`, and the targeted e2e spec

## 3. Release

- [ ] 3.1 Update version-bearing files via `python3 scripts/version.py set <next>`, commit, push and release as requested
