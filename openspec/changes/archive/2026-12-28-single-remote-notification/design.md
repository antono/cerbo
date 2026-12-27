# Design

## Context

`tauri-plugin-notification` gives every notification a random id unless one is
set. On Android, showing an id again replaces the notification. On Linux the
plugin ignores the id and always sends `replaces_id` 0, so every call adds one.

## Decisions

### D1. Android: a fixed id per vault
The id is a hash (FNV-1a, 32 bits) of the vault id: the same in every run, so
a restarted app replaces what the last run showed. Android stores nothing.

### D2. Linux: `notify-rust` directly
The app keeps the `NotificationHandle` per vault and calls `update()`, which
sends `replaces_id`. The handle also keeps the bus connection open; GNOME
closes a notification when its sender disconnects. If the user closed the
notification, the server shows it again under the same id.
Alternative: the plugin's `remove_active` and then `show`. It needs an action
listener to track notifications, and closes and reopens instead of updating.

### D3. Withdrawing
A second command, `git_clear_remote_notification`, is called where the window
drops its remote notice. Both commands run off the main thread, under one lock.

## Risks

- macOS and Windows get the plugin's behaviour: it cannot replace there.
- Android reports no window focus, so there the notification is also shown
  while the app is open, as before; it is still a single one.
