# Tasks

## 1. The client on a phone

- [x] 1.1 `Start::mobile`, no quit button and command, saving when the focus is lost
- [x] 1.2 Vaults: no folders to choose, add, import or show; no files outside the vault
- [x] 1.3 Picking files by handle; opening files through the share sheet
- [x] 1.4 Desktop-only parts off on Android: notifications, `/proc/locks`, `xdg-open`, SSH

## 2. The app

- [x] 2.1 Crate `cerbo-rune-android`: storage, certificates, key store, daemon, entry
- [x] 2.2 Manifest, icon, build script, `kotlinc` in the Android shell
- [x] 2.3 Docs: `docs/devenv.md`, `cerbruno/README.md`

## 3. Check

- [x] 3.1 All tests, clippy and parity; `nix build` of `cerbo-rune`
- [x] 3.2 APK builds and its library loads
- [x] 3.3 On an emulator: start, new vault, write, attach, clone (a public repository over https was fetched and refused, as it is no vault)
- [ ] 3.4 On a real phone
