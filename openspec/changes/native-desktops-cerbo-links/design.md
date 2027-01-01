# Design

- All three desktop packages declare the same scheme. The desktop entry is
  the only registration: there is no runtime registration, and the default
  handler in `mimeapps.list` is left to the person or the desktop.
- `cerbo-gtk` and `cerbo-rune` already take a `cerbo:` link as their
  positional argument; only the desktop entries need `%u` and `MimeType`.
- The GTK desktop entry's basename stays `info.antono.cerbo.gtk.desktop` (its
  app id); only its contents change.
