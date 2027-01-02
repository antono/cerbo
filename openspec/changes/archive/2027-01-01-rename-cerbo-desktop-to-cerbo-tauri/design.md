# Design

- No alias package or program: a wrapper would keep two names for one app, and
  two desktop entries would both claim `cerbo:` links.
- The desktop entry's basename, its `StartupWMClass` and the icon name follow
  the program's name: the window's `app_id` / `WM_CLASS` is the program name,
  and shells match windows to entries by it.
- The daemon only logs and shows a client's name; it decides nothing by it, so
  an older daemon accepts the new names.
- Archived changes keep the old name: they are history.
- Only the prefix of the identifiers changes. The two apps keep different ones
  (`.app`, `.gtk`), so both can be installed side by side.
- No migration on Android: an app cannot read another app's private storage.
  Vaults move by git sync: sync in the old app, then clone in the new one.
