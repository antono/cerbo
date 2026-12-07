# Tasks

## 1. Handover

- [x] 1.1 cerboid: `AdminAction::Shutdown { reason, from_protocol }` with graceful exit (stop accepting, drain write queue, end sessions, reject approvals with "Cerbo was updated"); tests
- [x] 1.2 Client connect path: on a lower daemon protocol, ask to exit (or SIGTERM after the socket-owner check for a daemon without admin lines), wait 10 s, start and connect; older client fails with the update message; start-lock race; tests with a fake old daemon on a temp socket
- [x] 1.3 Desktop note after a handover; `cerbo daemon status` text; man page DAEMON section

## 2. Verification

- [x] 2.1 `nix build .#cerbo .#cerbo-desktop .#cerboid`, `cargo test`, e2e green; `openspec validate restart-stale-daemon --strict`
