# Tasks

Progress inside an area is tracked per feature in `parity/<area>.tsv` and summed
by `parity.py` (`--missing` lists what is left).

## 1. Foundation

- [x] 1.1 Workspace: all crates, all dependencies, lockfile edge for `spareval`; the Tauri crates still pass `cargo check`
- [x] 1.2 `services`: src-tauri's logic without Tauri, with its unit tests
- [x] 1.3 `base`: area contract, event bus, actions with `GMenu` and shortcuts dialog, `AdwDialog` helpers, icons, zoom, `hig-check.sh`
- [x] 1.4 `markdown`: parser, highlighting, rendered view, Mermaid; page budget measured
- [x] 1.5 `driver` and `e2e` harness, one passing test of the assembled app

## 2. Areas

- [x] 2.1 Shell
- [x] 2.2 Tree
- [x] 2.3 Editor
- [x] 2.4 Preview
- [x] 2.5 Viewers
- [x] 2.6 Knowledge
- [x] 2.7 Vaults and git
- [x] 2.8 Agent

Decided with the user on the way: `[[Title]]` is plain text, only `cerbo:` links are
internal links; quitting asks only when something would be lost.

## 3. Integration

- [x] 3.1 All areas in one app, cross-area flows work
- [x] 3.2 E2e scenarios of every area, desktop and phone size
- [ ] 3.3 Nix package `cerbo-gtk` and flake checks

## 4. Verification

- [ ] 4.1 Parity checked against the running app by someone other than the author: 90% or more
- [ ] 4.2 Unit tests, e2e suite, `nix build` and `nix flake check` pass
- [ ] 4.3 Every view reviewed against `hig.md` from screenshots: light and dark, wide and narrow
- [ ] 4.4 Documentation: README, development guide, how to run the e2e suite
