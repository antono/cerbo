# Tasks

- [x] 1.1 `info.antono.cerbo.gtk.desktop`: `Exec=cerbo-gtk %u` and `MimeType=x-scheme-handler/cerbo;`; update the desktop-entry test
- [x] 1.2 `cerbo-rune.desktop`: `Exec=cerbo-rune %u` and `MimeType=x-scheme-handler/cerbo;`
- [x] 1.3 `nix/pkgs.nix`: check the scheme and `%u` for the GTK and Rune packages too
- [x] 1.4 Update `docs/desktop.md` to name all three desktops as handlers
- [x] 2.1 Build `.#cerbo-gtk` and `.#cerbo-rune` and run the desktop crate tests
- [x] 2.2 Run `openspec validate native-desktops-cerbo-links --strict`
