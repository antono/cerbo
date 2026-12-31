# Design

Facts and measurements: `spike.md`. Behaviour to reproduce: `inventory/`.
Look and interaction patterns: `hig.md`, which wins over the inventory's looks.

## Goals and non-goals

Goals: 90% weighted parity; a fast editor; e2e tests for every area on a
desktop and a phone-sized window; crates that several people can work on.

Non-goals: see the proposal.

## Crates

```
desktop/app        cerbo-gtk           the binary, puts the areas together
desktop/shell      cerbo-ui-shell      window, toolbar, layout, shortcuts, palette
desktop/tree       cerbo-ui-tree       sidebar, views, creation, trash, temporary
desktop/editor     cerbo-ui-editor     Write mode, pickers, autosave, conflicts
desktop/preview    cerbo-ui-preview    Read mode, outline, attachments, image/PDF/zoom
desktop/viewers    cerbo-ui-viewers    canvas, database, ontology
desktop/knowledge  cerbo-ui-knowledge  search, links, similar notes, SPARQL
desktop/vaults     cerbo-ui-vaults     vault dialogs, git, history, conflicts
desktop/agent      cerbo-ui-agent      agent panel, approvals, Agilo
desktop/markdown   cerbo-ui-markdown   parser, highlighting, rendered view, Mermaid
desktop/base       cerbo-ui            area contract, bus, widgets, icons, CSS
desktop/services   cerbo-services      src-tauri's logic with no Tauri and no GTK
desktop/driver     cerbo-test-driver   test socket, behind feature `test-driver`
desktop/e2e        cerbo-gtk-e2e       harness and tests
```

Dependencies go down only. Areas never depend on each other; they talk through
`AppMsg` (requests) and `EventBus` (news), both in `base`.

## Decisions

1. **src-tauri is not changed.** Its logic is copied into `services`. Two copies
   can drift, but the released app cannot break. Making src-tauri a thin layer
   over `services` is a follow-up.
2. **Blocking work never runs on the GTK thread.** Services methods block;
   components call them from commands. Answers carry the vault epoch and stale
   ones are dropped. Page saves go through one ordered queue per page.
3. **Rendered Markdown is one read-only `gtk::TextView`** with tags for prose and
   anchored widgets for tables, code, images and diagrams. Text can then be
   selected across paragraphs, which quoting to the agent needs. The spike
   measured a list of block widgets instead, so the page budget has to be
   measured again. If it fails, use that list. Editor, preview, canvas cards and
   the agent feed share this renderer.
4. **The editor keeps the exact Markdown in its buffer.** Marks are hidden with
   tags; widgets are overlays, never anchors.
5. **No web engine.** Mermaid through `merman`, PDF through `poppler-rs`, code
   colours through `syntect`. A diagram that cannot be drawn shows its source.
   Poppler is GPL; Cerbo is LGPL-3.0-or-later, so a binary with Poppler is
   distributed under the GPL. It sits behind the cargo feature `pdf`.
6. **One action registry** (id, label, hotkey, condition). It feeds the menus, the
   palette and `AdwShortcutsDialog`, and exports `GAction`s for `GMenu`. Keys go
   through one capture-phase controller, because they must work on every
   keyboard layout. It stands back while an `AdwDialog` is open, apart from the
   actions the inventory allows over dialogs.
7. **libadwaita and the GNOME HIG decide the look** (`hig.md`). Dialogs are
   `AdwDialog` and `AdwAlertDialog`, bars are `AdwHeaderBar`, panels are
   `AdwOverlaySplitView`, colours are the system's. This replaces the frameless
   window, the own toolbar, the web design tokens and the custom dialog keys of
   today's desktop specs.
8. **Zoom** scales `gtk-xft-dpi`; own CSS uses `rem` and libadwaita variables.
9. **Shared files.** Both desktops use the same config, cache and daemon. What only
   the new app keeps goes into `gtk.toml` in the config directory.
10. **Widget names equal today's `data-testid`**, so scenarios carry over.

## E2e

The app opens a unix socket when `CERBO_TEST_DRIVER` is set, in builds with the
feature `test-driver` only. Tests read state through it (widget tree, probes)
and act with XTEST keys and pointer. Each test owns an Xvfb, a D-Bus daemon and
XDG directories, so no ports are used and tests run in parallel.

## Risks

- Any new dependency can move `spareval` to sha2 0.11, which does not compile.
  All dependencies are added at once; the edge is checked after each change.
- Input methods near hidden text, Wayland and a real GPU were not tried.
- Two implementations of the desktop have to be kept while both exist.

## Sources

- GNOME HIG: https://developer.gnome.org/hig/
- relm4: https://relm4.org/book/stable/
- libadwaita: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/main/
- GtkSourceView: https://gnome.pages.gitlab.gnome.org/gtksourceview/gtksourceview5/
- pulldown-cmark: https://docs.rs/pulldown-cmark
- merman: https://docs.rs/merman
- poppler-rs: https://docs.rs/poppler-rs
