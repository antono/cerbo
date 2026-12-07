# Proposal

## Why

`cerboid` is started by the desktop app, `cerbo agent` or `cerbo mcp` and keeps running after Cerbo is updated. A new client that meets the old daemon detects the protocol mismatch but only prints "Run `cerbo daemon stop`, then `cerbo daemon start`"; the desktop app silently works with the old daemon's features (no git UI after the update to git support). Every update needs the user to find and stop the old daemon by hand.

## What Changes

- A client that finds a running cerboid speaking another protocol version asks it to exit and starts its own cerboid, instead of failing or printing a hint.
- The old daemon exits gracefully: it finishes writes in its queue, ends agent sessions with a "Cerbo was updated" reason, and leaves pending approvals rejected with that reason.
- A daemon too old to understand the exit request is stopped with SIGTERM to the pid it recorded, after the socket owner is checked to be that pid.
- A newer daemon is never replaced by an older client: an older client reports that Cerbo itself is out of date.

## Capabilities

### New Capabilities
- `daemon-version-handover`: how a client replaces a daemon of another protocol version.

### Modified Capabilities
- None in `openspec/specs/`.

## Impact

- `core/src/rpc/client.rs` (connect path), `cerboid` (graceful exit on an admin request), `cli/src/daemon.rs` (status text), desktop connect path in `src-tauri`.
- Man page: DAEMON section.
