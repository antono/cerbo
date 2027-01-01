# Register the native desktops as `cerbo:` link handlers

## Why

Only `cerbo-tauri` declares itself the handler of `cerbo:` URLs. A person with
several Cerbo desktops installed cannot pick `cerbo-gtk` or `cerbo-rune` for a
link, not even with a chooser such as Junction, because their desktop entries
name neither the scheme nor the link argument.

## What Changes

- `cerbo-gtk` and `cerbo-rune` declare `x-scheme-handler/cerbo` and pass the
  link to the program (`Exec=... %u`), as `cerbo-tauri` already does.
- The Nix package checks for both desktop entries that they declare the scheme
  and an `Exec` line ending in `%u`.
- The GTK desktop-entry test asserts the scheme and the argument instead of
  asserting that there is no `MimeType`.
- `docs/desktop.md` names all three desktops as handlers of `cerbo:` links.

Both programs already accept a `cerbo:` link as their positional argument, so
no program logic changes.

## Capabilities

### Modified Capabilities

- `os-link-handler`: every Linux desktop package registers its desktop entry
  as a handler of `cerbo:` links.

## Impact

`desktop/app/data/info.antono.cerbo.gtk.desktop`,
`cerbruno/data/cerbo-rune.desktop`, `desktop/app/src/main.rs`, `nix/pkgs.nix`
and `docs/desktop.md`. Whichever handler is the default in `mimeapps.list`
keeps receiving the links; the others become selectable in a chooser.
