# Rename `cerbo-desktop` to `cerbo-tauri`

## Why

Cerbo has two desktop apps: the Tauri one, `cerbo-desktop`, and the native
GTK one, `cerbo-gtk`. The name `cerbo-desktop` does not say which one it is.

Both apps also use identifiers under `io.cerbo`, a domain the project does not
own.

## What Changes

- **BREAKING**: the crate, the program, the Nix package and its check, the
  desktop entry, the icons and the `deb` release file of the Tauri app are
  named `cerbo-tauri`. There is no alias for the old name.
- The variable that names the app under test is `CERBO_TAURI_BIN` (was
  `CERBO_DESKTOP_BIN`), next to `CERBO_GTK_BIN`.
- The Tauri app gives the daemon the name `cerbo-tauri`, and the native
  desktop, which gave `cerbo-desktop` too, gives `cerbo-gtk`.
- **BREAKING**: the identifiers move from `io.cerbo` to `info.antono.cerbo`:
  `info.antono.cerbo.app` (Tauri, Android) and `info.antono.cerbo.gtk`. Android
  takes the new identifier for another app, which starts without the vaults of
  the old one. On the desktop the vaults stay where they are; the webview's
  own storage (theme, last chosen agent) starts anew.

The app's visible name (Cerbo) and where the desktop keeps vaults stay the same.

## Capabilities

### Modified Capabilities

- `os-link-handler`: the name of the program and of its desktop entry.
- `release-workflow`: the name of the `deb` file and of the app in the
  installation instructions.
- `native-desktop-ui`: the name of the app the Rune client lives beside.

## Impact

`src-tauri`, `desktop/services`, `nix/pkgs.nix`, `flake.nix`, the workflows,
the e2e suite, scripts and docs. Whoever installs the Nix package or made
`cerbo-desktop.desktop` the handler of `cerbo:` links has to use the new name.
