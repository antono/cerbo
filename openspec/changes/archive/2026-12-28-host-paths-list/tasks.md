## 1. Panel

- [x] 1.1 `HostAccessControl.svelte`: rows with path, Write switch, mode in words and trash; raising asks, lowering does not; the add form's checkbox becomes a switch. Verify: `bun run check` has no errors

## 2. Tests

- [x] 2.1 e2e `agent-host-paths` on the desktop: add a read path, raise it (cancel, then confirm), lower it, remove it; the stored list follows each step. Verify: the spec passes
- [x] 2.2 The same spec on a phone: the switch and trash of a long path are on screen. Verify: the phone run passes
