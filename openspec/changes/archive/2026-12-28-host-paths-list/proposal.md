# Proposal: Allowed paths as a list with a mode switch

## Why

The allowed paths of host access are drawn as loose text with a "read only"
label and a bare `×`; the mode cannot be changed without removing the path
and adding it again (reported on 2026-12-20).

## What Changes

- Each allowed path is a row: the path, a Write switch with its mode in words
  ("Read only" / "Read and write"), and a trash button.
- Turning Write on asks first, as adding a write path does; turning it off
  lowers the path at once.
- The add form's "Allow writing" checkbox becomes the same switch.

## Capabilities

### New Capabilities

- `agent-host-paths-panel`: how the agent panel shows and edits the allowed
  paths of host access.

### Modified Capabilities

None (the host access spec is still in the unarchived change
`add-agent-host-scope-and-mcp-skill`).

## Non-goals

- Changing what a mode allows, or the daemon's checks.
- Reordering or grouping paths.

## Impact

- `src/lib/agent/HostAccessControl.svelte` only; the daemon already replaces
  an entry added again with another mode (`core::agent::add_host_path`).
- e2e: a host-paths spec on the desktop and on a phone.
