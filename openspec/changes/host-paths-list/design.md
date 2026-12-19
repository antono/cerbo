# Design: Allowed paths as a list with a mode switch

## Context

`HostAccessControl.svelte` lists `host.paths` (`{path, write}`) and calls
`onAdd(path, write)` / `onRemove(path)`. `core::agent::add_host_path`
replaces an entry for the same path, so `onAdd(path, !write)` changes the
mode; nothing new is needed in the daemon.

## Goals / Non-Goals

Goals: one glance shows each path's mode; changing it takes one tap.
Non-goals: new modes, reordering, daemon changes.

## Decisions

- **D1 Row layout.** `[path … ellipsis] [Write switch] [mode in words] [trash]`.
  The path takes the free width and cuts with an ellipsis (full path in its
  title); the controls never wrap.
- **D2 Switch.** The shadcn-svelte `Switch` (bits-ui), the design system's
  component, `aria-label="Allow writing to <path>"`. Raising uses the same
  `ConfirmationDialog` and text (`writeWarning`) as adding a write path;
  until it is confirmed the switch shows the stored mode, because the row
  draws from `host.paths`, not from local state.
- **D3 Trash.** lucide `Trash2` icon button, `aria-label="Stop allowing
  <path>"`; no confirmation, since a path is added again in one step and
  removing only narrows access.
- **D4 Add form.** Its checkbox becomes the same `Switch`, labelled "Allow
  writing".

```
/home/me/Documents/inbox…      (○ ) Read only        🗑
/home/me/Projects/site/out     ( ●) Read and write   🗑
```

## Risks / Trade-offs

- A tap on the switch of the wrong row raises nothing without the
  confirmation; lowering is immediate but only narrows access.

## Sources

- [shadcn-svelte Switch](https://shadcn-svelte.com/docs/components/switch)
- [bits-ui Switch](https://bits-ui.com/docs/components/switch)
