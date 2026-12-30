# Tasks

## 1. Crate

- [x] 1.1 Add the `cerbruno` crate as its own workspace with Rune pinned; verify it builds and the main `Cargo.toml` and `Cargo.lock` are unchanged

## 2. Vault access

- [x] 2.1 Open a vault from `--vault` or the last active one, and list its tree in the stored order; verify with unit tests, including a folder that is not a vault
- [x] 2.2 Read and save a page with the conflict check; verify with unit tests that an outside change is kept and an unedited page is not written

## 3. Live preview

- [x] 3.1 Turn Markdown and a selection into styled and hidden ranges; verify with unit tests for each construct in the spec, code blocks and non-ASCII text

## 4. App

- [x] 4.1 Show the tree, open pages, and show a notice for other objects; verify with a headless test that clicks a row
- [x] 4.2 Edit a page with live preview and save after a pause, on page change and on close; verify with headless tests that type and read the file
- [x] 4.3 Render the tutorial vault with `--snap` in light and dark and look at the images

## 5. Integration

- [x] 5.1 Open a real window on Wayland and on X11; verify it draws and closes cleanly
- [x] 5.2 Measure typing at 5, 50 and 200 KB, start time, memory, binary size and closure; record them in `cerbruno/README.md` with how to run the app
- [x] 5.3 Verify nothing outside `cerbruno/`, `docs/`, `openspec/` and one variable in `devenv.nix` changed, and that the main workspace still checks with `--locked`
